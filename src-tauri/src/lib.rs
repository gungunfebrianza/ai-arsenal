mod models;
mod monitor;
mod providers;
mod sound;
mod storage;
mod tray_icon;

use std::io::Write;
use std::sync::atomic::Ordering;
use std::time::{Duration, Instant};

use chrono::Utc;
#[cfg(target_os = "macos")]
use tauri::menu::Submenu;
use tauri::menu::{CheckMenuItem, Menu, MenuItem, PredefinedMenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::window::{Effect, EffectState, EffectsBuilder};
use tauri::{
    AppHandle, Emitter, LogicalSize, Manager, PhysicalPosition, Rect, RunEvent, WebviewWindow,
    WindowEvent,
};
use tauri_plugin_autostart::{MacosLauncher, ManagerExt};
use tauri_plugin_global_shortcut::{GlobalShortcutExt, ShortcutState};
use tauri_plugin_notification::{Action, ActionType, NotificationExt};
use uuid::Uuid;

use crate::models::{
    AppSettings, BackupPayload, DashboardPayload, ManualService, ManualServiceInput,
    PathValidationResult,
};
use crate::monitor::{
    check_manual_service_alert, dispatch_notification, is_snoozed, poll_once, poll_single_provider,
    spawn_background_poller, sync_manual_service_by_id, sync_on_flyout_open,
    update_tray_appearance, AppState, TrayMenuHandles, ACTION_TYPE_QUOTA_ALERT,
    EVENT_STATE_UPDATED, EVENT_VISIBILITY_CHANGED, TRAY_ID,
};
use crate::providers::claude::{install_bridge_plugin, remove_bridge_plugin};
use crate::providers::codex::{shutdown_codex_client, shutdown_codex_client_sync};
use crate::providers::manual_sync::{delete_api_key, has_api_key, store_api_key};
use crate::providers::{
    collect_cli_diagnostics, expand_tilde, format_display_path, invalidate_cli_cache,
    is_executable_file,
};
use crate::sound::{cleanup_sound, play_notification_sound, SoundCue};
use crate::storage::{compute_burn_rates, AppStorage};
use crate::tray_icon::render_quota_tray_icon;

const MENU_SUMMARY: &str = "summary";
const MENU_RESET_WATCH: &str = "reset_watch";
const MENU_OPEN: &str = "open";
const MENU_REFRESH: &str = "refresh";
const MENU_NOTIFICATIONS: &str = "notifications";
const MENU_SOUND: &str = "sound";
const MENU_RESET_REMINDERS: &str = "reset_reminders";
const MENU_SNOOZE: &str = "snooze_2h";
const MENU_AUTOSTART: &str = "autostart";
const MENU_QUIT: &str = "quit";

fn apply_window_theme_effects(window: &WebviewWindow, theme: &str) {
    if theme == "glass" {
        #[cfg(target_os = "macos")]
        {
            let effects = EffectsBuilder::new()
                .effect(Effect::HudWindow)
                .state(EffectState::Active)
                .radius(12.0)
                .build();
            let _ = window.set_effects(effects);
        }
        #[cfg(target_os = "windows")]
        {
            let effects = EffectsBuilder::new()
                .effect(Effect::Acrylic)
                .build();
            if window.set_effects(effects).is_err() {
                let fallback = EffectsBuilder::new().effect(Effect::Mica).build();
                let _ = window.set_effects(fallback);
            }
        }
    } else {
        let _ = window.set_effects(None);
    }
}

fn height_for_preset(preset: &str) -> f64 {
    match preset {
        "compact" => 540.0,
        "tall" => 780.0,
        _ => 660.0,
    }
}

fn apply_window_height_preset(window: &WebviewWindow, preset: &str) {
    let target_h = height_for_preset(preset);
    let _ = window.set_size(LogicalSize::new(440.0, target_h));
}

/// Applies hardware-accelerated Windows 11 rounded corners (`DWMWCP_ROUND = 2`)
/// to our frameless tray flyout HWND. Safely no-ops on older Windows versions.
#[cfg(target_os = "windows")]
fn apply_windows11_rounded_corners(window: &WebviewWindow) {
    #[link(name = "dwmapi")]
    extern "system" {
        fn DwmSetWindowAttribute(
            hwnd: isize,
            dw_attribute: u32,
            pv_attribute: *const std::ffi::c_void,
            cb_attribute: u32,
        ) -> i32;
    }

    if let Ok(hwnd) = window.hwnd() {
        const DWMWA_WINDOW_CORNER_PREFERENCE: u32 = 33;
        const DWMWCP_ROUND: u32 = 2;
        unsafe {
            let _ = DwmSetWindowAttribute(
                hwnd.0 as isize,
                DWMWA_WINDOW_CORNER_PREFERENCE,
                (&DWMWCP_ROUND as *const u32).cast(),
                std::mem::size_of::<u32>() as u32,
            );
        }
    }
}

#[cfg(not(target_os = "windows"))]
fn apply_windows11_rounded_corners(_window: &WebviewWindow) {}

/// Positions the flyout neatly adjacent to the clicked tray icon (supporting top or bottom
/// taskbars, mixed-DPI multi-monitor macOS/Windows setups, and negative monitor coordinates).
fn position_flyout_window(window: &WebviewWindow, tray_rect: Option<Rect>) {
    let fallback_scale = window
        .scale_factor()
        .ok()
        .filter(|s| s.is_finite() && *s > 0.0)
        .or_else(|| {
            window
                .current_monitor()
                .ok()
                .flatten()
                .or_else(|| window.primary_monitor().ok().flatten())
                .map(|m| m.scale_factor())
        })
        .unwrap_or(1.0);

    // Derive logical dimensions from the current window (fallback 440x660) so we compute
    // the exact physical footprint on the TARGET monitor even when moving between 2x Retina
    // and 1x external displays on macOS.
    let (logical_w, logical_h) = window
        .outer_size()
        .map(|sz| (sz.width as f64 / fallback_scale, sz.height as f64 / fallback_scale))
        .unwrap_or((440.0, 660.0));

    let anchor_point: Option<(i32, i32)> = tray_rect.map(|r| {
        let (px, py) = match r.position {
            tauri::Position::Physical(p) => (p.x, p.y),
            tauri::Position::Logical(p) => (
                (p.x * fallback_scale).round() as i32,
                (p.y * fallback_scale).round() as i32,
            ),
        };
        let (sw, sh) = match r.size {
            tauri::Size::Physical(s) => (s.width as i32, s.height as i32),
            tauri::Size::Logical(s) => (
                (s.width * fallback_scale).round() as i32,
                (s.height * fallback_scale).round() as i32,
            ),
        };
        (px + sw / 2, py + sh / 2)
    });

    let monitor = anchor_point
        .and_then(|(ax, ay)| {
            window.available_monitors().ok().and_then(|list| {
                list.into_iter().find(|m| {
                    let mp = m.position();
                    let ms = m.size();
                    ax >= mp.x
                        && ax < mp.x + ms.width as i32
                        && ay >= mp.y
                        && ay < mp.y + ms.height as i32
                })
            })
        })
        .or_else(|| window.current_monitor().ok().flatten())
        .or_else(|| window.primary_monitor().ok().flatten());

    if let Some(monitor) = monitor {
        let work_area = monitor.work_area();
        let scale = monitor.scale_factor();
        let win_w = (logical_w * scale).round() as i32;
        let win_h = (logical_h * scale).round() as i32;
        let margin_pt = if cfg!(target_os = "macos") { 6.0 } else { 10.0 };
        let margin = (margin_pt * scale).round() as i32;

        let min_x = work_area.position.x + margin;
        let max_x = work_area.position.x + work_area.size.width as i32 - win_w - margin;
        let min_y = work_area.position.y + margin;
        let max_y = work_area.position.y + work_area.size.height as i32 - win_h - margin;

        let desired_x = anchor_point
            .map(|(ax, _)| ax - win_w / 2)
            .unwrap_or(max_x);

        let x = desired_x.clamp(min_x.min(max_x), max_x.max(min_x));

        // Detect top-docked taskbar / macOS menu bar vs bottom-docked taskbar
        let is_top_taskbar = anchor_point
            .map(|(_, ay)| ay < work_area.position.y + (work_area.size.height as i32) / 2)
            .unwrap_or(cfg!(target_os = "macos"));

        let y = if is_top_taskbar {
            min_y.min(max_y.max(min_y))
        } else {
            max_y.max(min_y)
        };

        let _ = window.set_position(PhysicalPosition::new(x, y));
    }
}

fn resolve_tray_rect(app: &AppHandle, tray_rect: Option<Rect>) -> Option<Rect> {
    tray_rect.or_else(|| {
        app.tray_by_id(TRAY_ID)
            .and_then(|tray| tray.rect().ok().flatten())
    })
}

fn show_flyout(app: &AppHandle, tray_rect: Option<Rect>) {
    if let Some(window) = app.get_webview_window("main") {
        let resolved_rect = resolve_tray_rect(app, tray_rect);
        position_flyout_window(&window, resolved_rect);
        let _ = window.show();
        let _ = window.unminimize();
        let _ = window.set_focus();
        let _ = app.emit(EVENT_VISIBILITY_CHANGED, true);
        sync_on_flyout_open(app.clone());
    }
}

fn hide_flyout(app: &AppHandle) {
    if let Some(window) = app.get_webview_window("main") {
        let _ = window.hide();
        let _ = app.emit(EVENT_VISIBILITY_CHANGED, false);
    }
}

fn toggle_flyout(app: &AppHandle, tray_rect: Option<Rect>) {
    if let Some(window) = app.get_webview_window("main") {
        let is_visible = window.is_visible().unwrap_or(false);
        if is_visible {
            hide_flyout(app);
        } else {
            show_flyout(app, tray_rect);
        }
    }
}

fn register_global_shortcut(app: &AppHandle, shortcut_str: Option<&str>) -> Result<(), String> {
    let gs = app.global_shortcut();
    let _ = gs.unregister_all();

    let Some(raw) = shortcut_str else {
        return Ok(());
    };
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Ok(());
    }

    gs.on_shortcut(trimmed, |app_handle, _shortcut, event| {
        if event.state == ShortcutState::Pressed {
            toggle_flyout(app_handle, None);
        }
    })
    .map_err(|e| format!("Failed to register global shortcut `{}`: {}", trimmed, e))
}

#[tauri::command]
async fn get_dashboard_state(app: AppHandle) -> Result<DashboardPayload, String> {
    let state = app.state::<AppState>();
    Ok(state.build_payload(&app).await)
}

#[tauri::command]
async fn refresh_now(app: AppHandle) -> Result<DashboardPayload, String> {
    invalidate_cli_cache();
    Ok(poll_once(&app).await)
}

#[tauri::command]
async fn refresh_provider(app: AppHandle, provider_id: String) -> Result<DashboardPayload, String> {
    invalidate_cli_cache();
    Ok(poll_single_provider(&app, &provider_id).await)
}

#[tauri::command]
async fn validate_cli_path(path: String) -> Result<PathValidationResult, String> {
    tokio::task::spawn_blocking(move || {
        let trimmed = path.trim();
        if trimmed.is_empty() {
            return PathValidationResult {
                exists: false,
                executable: false,
                resolved_path: String::new(),
            };
        }
        let expanded = expand_tilde(trimmed);
        let exists = expanded.exists();
        let executable = is_executable_file(&expanded);
        PathValidationResult {
            exists,
            executable,
            resolved_path: format_display_path(&expanded),
        }
    })
    .await
    .map_err(|e| format!("Path validation failed: {}", e))
}

#[tauri::command]
async fn browse_cli_path(app: AppHandle) -> Result<Option<String>, String> {
    let state = app.state::<AppState>();
    // Reject overlapping dialogs on rapid double-click
    if state
        .dialog_open
        .compare_exchange(false, true, Ordering::AcqRel, Ordering::Acquire)
        .is_err()
    {
        return Ok(None);
    }

    let res = tokio::task::spawn_blocking(|| {
        #[cfg(target_os = "macos")]
        {
            let out = std::process::Command::new("/usr/bin/osascript")
                .args([
                    "-e",
                    r#"POSIX path of (choose file with prompt "Select CLI executable")"#,
                ])
                .output()
                .map_err(|e| format!("Unable to open macOS file picker: {}", e))?;
            if !out.status.success() {
                return Ok(None);
            }
            let p = String::from_utf8_lossy(&out.stdout).trim().to_string();
            Ok((!p.is_empty()).then_some(p))
        }
        #[cfg(target_os = "windows")]
        {
            use std::os::windows::process::CommandExt;
            const CREATE_NO_WINDOW: u32 = 0x0800_0000;
            let script = r#"
Add-Type -AssemblyName System.Windows.Forms
$dlg = New-Object System.Windows.Forms.OpenFileDialog
$dlg.Title = 'Select CLI executable'
$dlg.Filter = 'Executables (*.exe;*.cmd;*.bat)|*.exe;*.cmd;*.bat|All files (*.*)|*.*'
if ($dlg.ShowDialog() -eq [System.Windows.Forms.DialogResult]::OK) { Write-Output $dlg.FileName }
"#;
            let out = std::process::Command::new("powershell")
                .args(["-NoProfile", "-STA", "-Command", script])
                .creation_flags(CREATE_NO_WINDOW)
                .output()
                .map_err(|e| format!("Unable to open Windows file picker: {}", e))?;
            if !out.status.success() {
                return Ok(None);
            }
            let p = String::from_utf8_lossy(&out.stdout).trim().to_string();
            Ok((!p.is_empty()).then_some(p))
        }
        #[cfg(not(any(target_os = "macos", target_os = "windows")))]
        {
            Ok(None)
        }
    })
    .await
    .map_err(|e| format!("File picker task failed: {}", e));

    // Re-focus flyout before clearing `dialog_open` so transient blur events never hide it
    if let Some(window) = app.get_webview_window("main") {
        let _ = window.show();
        let _ = window.set_focus();
    }
    state.dialog_open.store(false, Ordering::Release);

    res?
}

#[tauri::command]
async fn browse_backup_json(app: AppHandle) -> Result<Option<String>, String> {
    const MAX_BACKUP_BYTES: u64 = 5 * 1024 * 1024;
    let state = app.state::<AppState>();
    if state
        .dialog_open
        .compare_exchange(false, true, Ordering::AcqRel, Ordering::Acquire)
        .is_err()
    {
        return Ok(None);
    }

    let res = tokio::task::spawn_blocking(|| {
        let chosen_path: Option<String> = {
            #[cfg(target_os = "macos")]
            {
                let out = std::process::Command::new("/usr/bin/osascript")
                    .args([
                        "-e",
                        r#"POSIX path of (choose file with prompt "Select AI Arsenal backup JSON" of type {"public.json", "json"})"#,
                    ])
                    .output()
                    .map_err(|e| format!("Unable to open macOS file picker: {}", e))?;
                if !out.status.success() {
                    None
                } else {
                    let p = String::from_utf8_lossy(&out.stdout).trim().to_string();
                    (!p.is_empty()).then_some(p)
                }
            }
            #[cfg(target_os = "windows")]
            {
                use std::os::windows::process::CommandExt;
                const CREATE_NO_WINDOW: u32 = 0x0800_0000;
                let script = r#"
Add-Type -AssemblyName System.Windows.Forms
$dlg = New-Object System.Windows.Forms.OpenFileDialog
$dlg.Title = 'Select AI Arsenal backup JSON'
$dlg.Filter = 'JSON backups (*.json)|*.json|All files (*.*)|*.*'
if ($dlg.ShowDialog() -eq [System.Windows.Forms.DialogResult]::OK) { Write-Output $dlg.FileName }
"#;
                let out = std::process::Command::new("powershell")
                    .args(["-NoProfile", "-STA", "-Command", script])
                    .creation_flags(CREATE_NO_WINDOW)
                    .output()
                    .map_err(|e| format!("Unable to open Windows file picker: {}", e))?;
                if !out.status.success() {
                    None
                } else {
                    let p = String::from_utf8_lossy(&out.stdout).trim().to_string();
                    (!p.is_empty()).then_some(p)
                }
            }
            #[cfg(not(any(target_os = "macos", target_os = "windows")))]
            {
                None
            }
        };

        match chosen_path {
            Some(path) => {
                let meta = std::fs::metadata(&path)
                    .map_err(|e| format!("Failed to inspect backup file: {}", e))?;
                if meta.len() > MAX_BACKUP_BYTES {
                    return Err("Backup file is too large (maximum 5 MB).".to_string());
                }
                let text = std::fs::read_to_string(&path)
                    .map_err(|e| format!("Failed to read backup file: {}", e))?;
                Ok(Some(text))
            }
            None => Ok(None),
        }
    })
    .await
    .map_err(|e| format!("Backup file picker task failed: {}", e));

    if let Some(window) = app.get_webview_window("main") {
        let _ = window.show();
        let _ = window.set_focus();
    }
    state.dialog_open.store(false, Ordering::Release);

    res?
}

fn clean_settings(mut settings: AppSettings) -> AppSettings {
    settings.poll_interval_secs = settings.poll_interval_secs.clamp(15, 3600);
    // Keep at least 1% separation between Critical and Warning thresholds (matches DualRangeBar)
    settings.warn_threshold_pct = settings.warn_threshold_pct.clamp(2, 95);
    settings.critical_threshold_pct = settings
        .critical_threshold_pct
        .clamp(1, settings.warn_threshold_pct - 1);
    settings.notification_sound_volume = settings.notification_sound_volume.clamp(10, 100);
    settings.reset_reminder_min_remaining_pct =
        settings.reset_reminder_min_remaining_pct.clamp(1, 95);
    settings.quiet_hours_start %= 24;
    settings.quiet_hours_end %= 24;
    if !matches!(
        settings.notification_sound_style.as_str(),
        "chime" | "ping" | "radar" | "system"
    ) {
        settings.notification_sound_style = "chime".to_string();
    }
    if !matches!(
        settings.theme.as_str(),
        "obsidian" | "midnight" | "glass" | "light" | "system"
    ) {
        settings.theme = "obsidian".to_string();
    }
    if !matches!(
        settings.menu_bar_display_mode.as_str(),
        "icon_only" | "lowest_pct" | "multi_summary"
    ) {
        settings.menu_bar_display_mode = "icon_only".to_string();
    }
    if !matches!(
        settings.window_height_preset.as_str(),
        "compact" | "standard" | "tall"
    ) {
        settings.window_height_preset = "standard".to_string();
    }
    let known = ["antigravity", "codex", "claude"];
    let mut normalized_order: Vec<String> = Vec::new();
    for id in &settings.provider_order {
        if known.contains(&id.as_str()) && !normalized_order.contains(id) {
            normalized_order.push(id.clone());
        }
    }
    for k in known {
        if !normalized_order.iter().any(|x| x == k) {
            normalized_order.push(k.to_string());
        }
    }
    settings.provider_order = normalized_order;

    let mut cleaned_hidden: Vec<String> = Vec::new();
    for id in &settings.hidden_providers {
        if known.contains(&id.as_str()) && !cleaned_hidden.contains(id) {
            cleaned_hidden.push(id.clone());
        }
    }
    // Never allow hiding all known live providers (prevents empty infinite-spinner state)
    if cleaned_hidden.len() >= known.len() {
        if let Some(first) = settings.provider_order.first() {
            cleaned_hidden.retain(|id| id != first);
        }
    }
    settings.hidden_providers = cleaned_hidden;
    settings
}

fn sanitize_cadence(cadence: Option<String>) -> Option<String> {
    cadence.and_then(|c| match c.trim() {
        "daily" | "weekly" | "monthly" => Some(c.trim().to_string()),
        _ => None,
    })
}

fn sanitize_api_provider(provider: Option<String>) -> Option<String> {
    provider.and_then(|p| match p.trim() {
        "openrouter" | "deepseek" => Some(p.trim().to_string()),
        _ => None,
    })
}

fn sanitize_unit(unit: &str) -> String {
    if matches!(unit, "percent" | "credits" | "usd" | "requests") {
        unit.to_string()
    } else {
        "percent".to_string()
    }
}

fn sanitize_display_mode(mode: &str) -> String {
    if matches!(mode, "remaining" | "used") {
        mode.to_string()
    } else {
        "remaining".to_string()
    }
}

fn sanitize_bounds(current_value: f64, max_value: f64) -> (f64, f64) {
    let safe_max = if max_value.is_finite() {
        max_value.max(1.0)
    } else {
        100.0
    };
    let safe_cur = if current_value.is_finite() {
        current_value.clamp(0.0, safe_max)
    } else {
        0.0
    };
    (safe_cur, safe_max)
}

fn sanitize_backup_payload(
    backup: BackupPayload,
) -> Result<(AppSettings, Vec<ManualService>), String> {
    if backup.version != 1 {
        return Err(format!(
            "Unsupported backup version {} (expected version 1).",
            backup.version
        ));
    }

    let settings = clean_settings(backup.settings);
    let mut seen_ids = std::collections::HashSet::new();
    let mut cleaned_services = Vec::with_capacity(backup.manual_services.len());
    let now = Utc::now().to_rfc3339();

    for mut svc in backup.manual_services {
        let name = svc.name.trim().to_string();
        if name.is_empty() {
            continue;
        }
        svc.name = name;
        svc.subtitle = svc.subtitle.trim().to_string();
        if svc.id.trim().is_empty() || !seen_ids.insert(svc.id.clone()) {
            svc.id = Uuid::new_v4().to_string();
            seen_ids.insert(svc.id.clone());
        }
        svc.unit = sanitize_unit(&svc.unit);
        svc.display_mode = sanitize_display_mode(&svc.display_mode);
        let (cur_val, max_val) = sanitize_bounds(svc.current_value, svc.max_value);
        svc.max_value = max_val;
        svc.current_value = cur_val;
        svc.reset_cadence = sanitize_cadence(svc.reset_cadence);
        svc.api_provider = sanitize_api_provider(svc.api_provider);
        // Keychain status is probed asynchronously off-lock in `import_backup_json`
        svc.has_api_key = false;
        svc.last_sync_error = None;
        svc.alert_below_pct = svc.alert_below_pct.map(|v| v.clamp(1, 95));
        if svc.updated_at.trim().is_empty() {
            svc.updated_at = now.clone();
        }
        cleaned_services.push(svc);
    }

    Ok((settings, cleaned_services))
}

/// Attempts to register `next_shortcut`. If registration fails, restores `prev_shortcut`
/// so the user never loses their working hotkey.
fn swap_global_shortcut(
    app: &AppHandle,
    prev_shortcut: Option<&str>,
    next_shortcut: Option<&str>,
) -> Result<(), String> {
    match register_global_shortcut(app, next_shortcut) {
        Ok(()) => Ok(()),
        Err(err) => {
            let _ = register_global_shortcut(app, prev_shortcut);
            Err(err)
        }
    }
}

#[tauri::command]
async fn update_settings(
    app: AppHandle,
    settings: AppSettings,
) -> Result<DashboardPayload, String> {
    let state = app.state::<AppState>();
    let _write_guard = state.write_lock.lock().await;
    let cleaned = clean_settings(settings);

    let (prev_shortcut, shortcut_changed, storage) = {
        let guard = state.inner.lock().await;
        (
            guard.settings.global_shortcut.clone(),
            cleaned.global_shortcut != guard.settings.global_shortcut,
            guard.storage.clone(),
        )
    };

    // Register BEFORE saving so a claimed shortcut never corrupts settings.json
    if shortcut_changed {
        swap_global_shortcut(
            &app,
            prev_shortcut.as_deref(),
            cleaned.global_shortcut.as_deref(),
        )?;
    }

    if let Err(err) = storage.save_settings_async(cleaned.clone()).await {
        if shortcut_changed {
            let _ = register_global_shortcut(&app, prev_shortcut.as_deref());
        }
        return Err(err);
    }

    let (
        providers_snapshot,
        manual_snapshot,
        should_repoll,
        path_changed,
        theme_changed,
        height_changed,
        tray_handles,
    ) = {
        let mut guard = state.inner.lock().await;
        let reminder_activated =
            (!guard.settings.notifications_enabled && cleaned.notifications_enabled)
                || (!guard.settings.reset_reminders_enabled && cleaned.reset_reminders_enabled)
                || (cleaned.reset_reminder_min_remaining_pct
                    < guard.settings.reset_reminder_min_remaining_pct);
        let paths_changed = cleaned.agy_path_override != guard.settings.agy_path_override
            || cleaned.codex_path_override != guard.settings.codex_path_override;
        let visibility_changed = cleaned.hidden_providers != guard.settings.hidden_providers;
        let theme_changed = cleaned.theme != guard.settings.theme;
        let height_changed = cleaned.window_height_preset != guard.settings.window_height_preset;
        let needs_poll = cleaned.poll_interval_secs != guard.settings.poll_interval_secs
            || paths_changed
            || visibility_changed
            || reminder_activated;

        guard.settings = cleaned.clone();
        guard.revision = guard.revision.wrapping_add(1);
        (
            guard.providers.clone(),
            guard.manual_services.clone(),
            needs_poll,
            paths_changed,
            theme_changed,
            height_changed,
            guard.tray_handles.clone(),
        )
    };

    if theme_changed || height_changed {
        if let Some(window) = app.get_webview_window("main") {
            if theme_changed {
                apply_window_theme_effects(&window, &cleaned.theme);
            }
            if height_changed {
                apply_window_height_preset(&window, &cleaned.window_height_preset);
                let resolved_rect = resolve_tray_rect(&app, None);
                position_flyout_window(&window, resolved_rect);
            }
        }
    }

    if path_changed {
        invalidate_cli_cache();
        let cfg_for_diag = cleaned.clone();
        if let Ok(diags) =
            tokio::task::spawn_blocking(move || collect_cli_diagnostics(&cfg_for_diag)).await
        {
            let mut guard = state.inner.lock().await;
            guard.cli_diagnostics = diags;
        }
    }
    update_tray_appearance(
        &app,
        &providers_snapshot,
        &manual_snapshot,
        &cleaned,
        &tray_handles,
    );
    if should_repoll {
        state.poll_trigger.notify_one();
    }

    Ok(state.build_payload(&app).await)
}

#[tauri::command]
async fn snooze_alerts(app: AppHandle, hours: Option<u32>) -> Result<DashboardPayload, String> {
    let state = app.state::<AppState>();
    let _write_guard = state.write_lock.lock().await;
    let (storage, next_settings) = {
        let guard = state.inner.lock().await;
        let mut next = guard.settings.clone();
        next.snooze_until = match hours {
            Some(h) if h > 0 => {
                Some((Utc::now() + chrono::Duration::hours(h.min(24) as i64)).to_rfc3339())
            }
            _ => None,
        };
        (guard.storage.clone(), next)
    };

    storage.save_settings_async(next_settings.clone()).await?;

    let (providers_snapshot, manual_snapshot, tray_handles) = {
        let mut guard = state.inner.lock().await;
        guard.settings = next_settings.clone();
        guard.revision = guard.revision.wrapping_add(1);
        (
            guard.providers.clone(),
            guard.manual_services.clone(),
            guard.tray_handles.clone(),
        )
    };
    update_tray_appearance(
        &app,
        &providers_snapshot,
        &manual_snapshot,
        &next_settings,
        &tray_handles,
    );
    Ok(state.build_payload(&app).await)
}

#[tauri::command]
async fn set_autostart(app: AppHandle, enabled: bool) -> Result<DashboardPayload, String> {
    if enabled {
        app.autolaunch().enable().map_err(|e| e.to_string())?;
    } else {
        app.autolaunch().disable().map_err(|e| e.to_string())?;
    }

    let state = app.state::<AppState>();
    {
        let mut guard = state.inner.lock().await;
        guard.autostart_enabled_cache = Some(enabled);
        guard.revision = guard.revision.wrapping_add(1);
        if let Some(ref item) = guard.autostart_menu_item {
            let _ = item.set_checked(enabled);
        }
    }

    Ok(state.build_payload(&app).await)
}

#[tauri::command]
async fn upsert_manual_service(
    app: AppHandle,
    input: ManualServiceInput,
) -> Result<DashboardPayload, String> {
    let trimmed_name = input.name.trim().to_string();
    if trimmed_name.is_empty() {
        return Err("Service name cannot be empty.".to_string());
    }

    let state = app.state::<AppState>();
    let _write_guard = state.write_lock.lock().await;
    let now = Utc::now().to_rfc3339();
    let mut key_to_delete: Option<String> = None;
    let (storage, services_to_save, saved_svc) = {
        let guard = state.inner.lock().await;
        let (cur_val, max_val) = sanitize_bounds(input.current_value, input.max_value);
        let unit = sanitize_unit(&input.unit);
        let display_mode = sanitize_display_mode(&input.display_mode);
        let alert_pct = input.alert_below_pct.map(|v| v.clamp(1, 95));
        let subtitle = input.subtitle.trim().to_string();
        let reset_label = input
            .reset_label
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty());
        let reset_cadence = sanitize_cadence(input.reset_cadence);
        let next_reset_at = input
            .next_reset_at
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty() && chrono::DateTime::parse_from_rfc3339(s).is_ok());
        let api_provider = sanitize_api_provider(input.api_provider);

        let mut next_services = guard.manual_services.clone();
        let saved_svc = if let Some(ref existing_id) = input.id {
            if let Some(existing) = next_services.iter_mut().find(|s| s.id == *existing_id) {
                existing.name = trimmed_name;
                existing.subtitle = subtitle;
                existing.icon_key = input.icon_key;
                existing.accent_color = input.accent_color;
                existing.unit = unit;
                existing.display_mode = display_mode;
                existing.current_value = cur_val;
                existing.max_value = max_val;
                existing.reset_label = reset_label;
                existing.reset_cadence = reset_cadence;
                existing.next_reset_at = next_reset_at;
                existing.auto_reset_enabled = input.auto_reset_enabled;
                if existing.api_provider != api_provider {
                    existing.last_sync_error = None;
                    if api_provider.is_none() && existing.has_api_key {
                        existing.has_api_key = false;
                        key_to_delete = Some(existing.id.clone());
                    }
                }
                existing.api_provider = api_provider;
                existing.notes = input.notes;
                existing.alert_below_pct = alert_pct;
                existing.updated_at = now;
                Some(existing.clone())
            } else {
                None
            }
        } else {
            let created = ManualService {
                id: Uuid::new_v4().to_string(),
                name: trimmed_name,
                subtitle,
                icon_key: input.icon_key,
                accent_color: input.accent_color,
                unit,
                display_mode,
                current_value: cur_val,
                max_value: max_val,
                reset_label,
                reset_cadence,
                next_reset_at,
                auto_reset_enabled: input.auto_reset_enabled,
                api_provider,
                has_api_key: false,
                last_sync_error: None,
                notes: input.notes,
                alert_below_pct: alert_pct,
                updated_at: now,
            };
            next_services.push(created.clone());
            Some(created)
        };
        (guard.storage.clone(), next_services, saved_svc)
    };

    if let Some(orphan_id) = key_to_delete {
        let _ = tokio::task::spawn_blocking(move || delete_api_key(&orphan_id)).await;
    }

    if saved_svc.is_some() {
        storage
            .save_manual_services_async(services_to_save.clone())
            .await?;

        let (providers_snap, manual_snap, settings_snap, tray_handles) = {
            let mut guard = state.inner.lock().await;
            guard.manual_services = services_to_save;
            guard.revision = guard.revision.wrapping_add(1);
            if let Some(ref svc) = saved_svc {
                let settings_clone = guard.settings.clone();
                check_manual_service_alert(&app, svc, &settings_clone, &mut guard.alert_levels_sent);
            }
            (
                guard.providers.clone(),
                guard.manual_services.clone(),
                guard.settings.clone(),
                guard.tray_handles.clone(),
            )
        };
        update_tray_appearance(
            &app,
            &providers_snap,
            &manual_snap,
            &settings_snap,
            &tray_handles,
        );
    }

    Ok(state.build_payload(&app).await)
}

#[tauri::command]
async fn update_manual_service_value(
    app: AppHandle,
    id: String,
    current_value: f64,
) -> Result<DashboardPayload, String> {
    if !current_value.is_finite() {
        return Err("Service value must be a finite number.".to_string());
    }

    let state = app.state::<AppState>();
    let _write_guard = state.write_lock.lock().await;
    let now = Utc::now().to_rfc3339();
    let (storage, services_to_save, updated) = {
        let guard = state.inner.lock().await;
        let mut next_services = guard.manual_services.clone();
        let updated = if let Some(svc) = next_services.iter_mut().find(|s| s.id == id) {
            let (cur_val, max_val) = sanitize_bounds(current_value, svc.max_value);
            svc.max_value = max_val;
            svc.current_value = cur_val;
            svc.updated_at = now;
            Some(svc.clone())
        } else {
            None
        };
        (guard.storage.clone(), next_services, updated)
    };

    if let Some(ref svc) = updated {
        storage
            .save_manual_services_async(services_to_save.clone())
            .await?;

        let (providers_snap, manual_snap, settings_snap, tray_handles) = {
            let mut guard = state.inner.lock().await;
            guard.manual_services = services_to_save;
            guard.revision = guard.revision.wrapping_add(1);
            let settings_clone = guard.settings.clone();
            check_manual_service_alert(&app, svc, &settings_clone, &mut guard.alert_levels_sent);
            (
                guard.providers.clone(),
                guard.manual_services.clone(),
                guard.settings.clone(),
                guard.tray_handles.clone(),
            )
        };
        update_tray_appearance(
            &app,
            &providers_snap,
            &manual_snap,
            &settings_snap,
            &tray_handles,
        );
    }

    Ok(state.build_payload(&app).await)
}

#[tauri::command]
async fn reorder_manual_services(
    app: AppHandle,
    ordered_ids: Vec<String>,
) -> Result<DashboardPayload, String> {
    let state = app.state::<AppState>();
    let _write_guard = state.write_lock.lock().await;
    let (storage, services_to_save) = {
        let guard = state.inner.lock().await;
        let mut remaining = guard.manual_services.clone();
        let mut reordered = Vec::with_capacity(remaining.len());
        for id in &ordered_ids {
            if let Some(pos) = remaining.iter().position(|s| s.id == *id) {
                reordered.push(remaining.remove(pos));
            }
        }
        reordered.append(&mut remaining);
        (guard.storage.clone(), reordered)
    };

    storage
        .save_manual_services_async(services_to_save.clone())
        .await?;

    {
        let mut guard = state.inner.lock().await;
        guard.manual_services = services_to_save;
        guard.revision = guard.revision.wrapping_add(1);
    }

    Ok(state.build_payload(&app).await)
}

#[tauri::command]
async fn delete_manual_service(app: AppHandle, id: String) -> Result<DashboardPayload, String> {
    let state = app.state::<AppState>();
    let _write_guard = state.write_lock.lock().await;
    let (storage, services_to_save, existed) = {
        let guard = state.inner.lock().await;
        let mut next_services = guard.manual_services.clone();
        let before = next_services.len();
        next_services.retain(|s| s.id != id);
        let existed = next_services.len() != before;
        (guard.storage.clone(), next_services, existed)
    };

    if existed {
        storage
            .save_manual_services_async(services_to_save.clone())
            .await?;

        let (providers_snap, manual_snap, settings_snap, tray_handles) = {
            let mut guard = state.inner.lock().await;
            guard.manual_services = services_to_save;
            guard.alert_levels_sent.remove(&format!("manual:{}", id));
            guard.revision = guard.revision.wrapping_add(1);
            (
                guard.providers.clone(),
                guard.manual_services.clone(),
                guard.settings.clone(),
                guard.tray_handles.clone(),
            )
        };
        update_tray_appearance(
            &app,
            &providers_snap,
            &manual_snap,
            &settings_snap,
            &tray_handles,
        );
    }

    Ok(state.build_payload(&app).await)
}

#[tauri::command]
async fn restore_manual_service(
    app: AppHandle,
    mut service: ManualService,
    index: usize,
) -> Result<DashboardPayload, String> {
    // Check Keychain status off-lock on a blocking pool thread
    if service.api_provider.is_some() {
        let sid = service.id.clone();
        service.has_api_key = tokio::task::spawn_blocking(move || has_api_key(&sid))
            .await
            .unwrap_or(false);
    }

    let state = app.state::<AppState>();
    let _write_guard = state.write_lock.lock().await;
    let (storage, services_to_save) = {
        let guard = state.inner.lock().await;
        let mut next = guard.manual_services.clone();
        if !next.iter().any(|s| s.id == service.id) {
            let pos = index.min(next.len());
            next.insert(pos, service);
        }
        (guard.storage.clone(), next)
    };

    storage
        .save_manual_services_async(services_to_save.clone())
        .await?;

    let (providers_snap, manual_snap, settings_snap, tray_handles) = {
        let mut guard = state.inner.lock().await;
        guard.manual_services = services_to_save;
        guard.revision = guard.revision.wrapping_add(1);
        (
            guard.providers.clone(),
            guard.manual_services.clone(),
            guard.settings.clone(),
            guard.tray_handles.clone(),
        )
    };
    update_tray_appearance(
        &app,
        &providers_snap,
        &manual_snap,
        &settings_snap,
        &tray_handles,
    );

    Ok(state.build_payload(&app).await)
}

#[tauri::command]
async fn set_manual_api_key(
    app: AppHandle,
    service_id: String,
    api_key: String,
) -> Result<DashboardPayload, String> {
    let sid_clone = service_id.clone();
    let stored = tokio::task::spawn_blocking(move || store_api_key(&sid_clone, &api_key))
        .await
        .map_err(|e| format!("Keychain task failed: {}", e))??;

    let state = app.state::<AppState>();
    let _write_guard = state.write_lock.lock().await;
    let (storage, services_to_save) = {
        let guard = state.inner.lock().await;
        let mut next = guard.manual_services.clone();
        if let Some(svc) = next.iter_mut().find(|s| s.id == service_id) {
            svc.has_api_key = stored;
            if !stored {
                svc.last_sync_error = None;
            }
        }
        (guard.storage.clone(), next)
    };
    storage
        .save_manual_services_async(services_to_save.clone())
        .await?;
    {
        let mut guard = state.inner.lock().await;
        guard.manual_services = services_to_save;
        guard.revision = guard.revision.wrapping_add(1);
    }

    if stored {
        let _ = sync_manual_service_by_id(&app, &service_id).await;
    }

    Ok(state.build_payload(&app).await)
}

#[tauri::command]
async fn sync_manual_service_now(
    app: AppHandle,
    service_id: String,
) -> Result<DashboardPayload, String> {
    sync_manual_service_by_id(&app, &service_id).await
}

#[tauri::command]
async fn export_backup_json(app: AppHandle) -> Result<String, String> {
    let state = app.state::<AppState>();
    let guard = state.inner.lock().await;
    let backup = BackupPayload {
        version: 1,
        exported_at: Utc::now().to_rfc3339(),
        settings: guard.settings.clone(),
        manual_services: guard.manual_services.clone(),
    };
    serde_json::to_string_pretty(&backup).map_err(|e| e.to_string())
}

#[tauri::command]
async fn export_backup_to_downloads(app: AppHandle) -> Result<String, String> {
    let json = export_backup_json(app.clone()).await?;
    let stamp = chrono::Local::now().format("%Y-%m-%d-%H%M%S");
    let filename = format!("ai-arsenal-backup-{}.json", stamp);

    let target_dir = app
        .path()
        .download_dir()
        .or_else(|_| app.path().app_data_dir())
        .map_err(|e| e.to_string())?;

    tokio::task::spawn_blocking(move || {
        std::fs::create_dir_all(&target_dir).map_err(|e| e.to_string())?;
        let target_path = target_dir.join(filename);
        let tmp_path = target_dir.join(format!(
            ".ai-arsenal-backup.{}.{}.tmp",
            std::process::id(),
            Uuid::new_v4().simple()
        ));
        {
            let mut file = std::fs::File::create(&tmp_path).map_err(|e| e.to_string())?;
            file.write_all(json.as_bytes()).map_err(|e| {
                let _ = std::fs::remove_file(&tmp_path);
                e.to_string()
            })?;
            file.sync_all().map_err(|e| {
                let _ = std::fs::remove_file(&tmp_path);
                e.to_string()
            })?;
        }
        if let Err(e) = std::fs::rename(&tmp_path, &target_path) {
            let _ = std::fs::remove_file(&tmp_path);
            return Err(e.to_string());
        }
        Ok(target_path.display().to_string())
    })
    .await
    .map_err(|e| format!("Backup export task failed: {}", e))?
}

#[tauri::command]
async fn import_backup_json(app: AppHandle, json_text: String) -> Result<DashboardPayload, String> {
    let backup: BackupPayload = serde_json::from_str(&json_text)
        .map_err(|e| format!("Invalid AI Arsenal backup JSON: {}", e))?;
    let (mut cleaned_settings, mut cleaned_services) = sanitize_backup_payload(backup)?;

    // Probe OS Keychain status off-lock on a blocking pool thread
    let ids_to_probe: Vec<String> = cleaned_services
        .iter()
        .filter(|s| s.api_provider.is_some())
        .map(|s| s.id.clone())
        .collect();
    if !ids_to_probe.is_empty() {
        let found_keys: std::collections::HashSet<String> =
            tokio::task::spawn_blocking(move || {
                ids_to_probe
                    .into_iter()
                    .filter(|id| has_api_key(id))
                    .collect()
            })
            .await
            .unwrap_or_default();
        for svc in &mut cleaned_services {
            if svc.api_provider.is_some() {
                svc.has_api_key = found_keys.contains(&svc.id);
            }
        }
    }

    let state = app.state::<AppState>();
    let _write_guard = state.write_lock.lock().await;
    let (prev_settings, storage) = {
        let guard = state.inner.lock().await;
        (guard.settings.clone(), guard.storage.clone())
    };
    let prev_shortcut = prev_settings.global_shortcut.clone();
    let shortcut_changed = cleaned_settings.global_shortcut != prev_shortcut;

    if shortcut_changed {
        if swap_global_shortcut(
            &app,
            prev_shortcut.as_deref(),
            cleaned_settings.global_shortcut.as_deref(),
        )
        .is_err()
        {
            // Keep persisted shortcut aligned with the restored OS hotkey
            cleaned_settings.global_shortcut = prev_shortcut.clone();
        }
    }

    // Persist both files off-lock with rollback if the second write fails
    if let Err(err) = storage.save_settings_async(cleaned_settings.clone()).await {
        if shortcut_changed {
            let _ = register_global_shortcut(&app, prev_shortcut.as_deref());
        }
        return Err(err);
    }
    if let Err(err) = storage
        .save_manual_services_async(cleaned_services.clone())
        .await
    {
        let _ = storage.save_settings_async(prev_settings).await;
        if shortcut_changed {
            let _ = register_global_shortcut(&app, prev_shortcut.as_deref());
        }
        return Err(err);
    }

    let valid_manual_keys: std::collections::HashSet<String> = cleaned_services
        .iter()
        .map(|s| format!("manual:{}", s.id))
        .collect();

    let (
        providers_snapshot,
        manual_snapshot,
        should_repoll,
        path_changed,
        theme_changed,
        height_changed,
        tray_handles,
    ) = {
        let mut guard = state.inner.lock().await;
        let reminder_activated =
            (!guard.settings.notifications_enabled && cleaned_settings.notifications_enabled)
                || (!guard.settings.reset_reminders_enabled
                    && cleaned_settings.reset_reminders_enabled)
                || (cleaned_settings.reset_reminder_min_remaining_pct
                    < guard.settings.reset_reminder_min_remaining_pct);
        let paths_changed = cleaned_settings.agy_path_override != guard.settings.agy_path_override
            || cleaned_settings.codex_path_override != guard.settings.codex_path_override;
        let visibility_changed = cleaned_settings.hidden_providers != guard.settings.hidden_providers;
        let theme_changed = cleaned_settings.theme != guard.settings.theme;
        let height_changed =
            cleaned_settings.window_height_preset != guard.settings.window_height_preset;
        let needs_poll = cleaned_settings.poll_interval_secs != guard.settings.poll_interval_secs
            || paths_changed
            || visibility_changed
            || reminder_activated;

        guard.settings = cleaned_settings.clone();
        guard.manual_services = cleaned_services;
        // Prune alert state for any manual services that no longer exist after import
        guard
            .alert_levels_sent
            .retain(|k, _| !k.starts_with("manual:") || valid_manual_keys.contains(k));
        guard.revision = guard.revision.wrapping_add(1);
        (
            guard.providers.clone(),
            guard.manual_services.clone(),
            needs_poll,
            paths_changed,
            theme_changed,
            height_changed,
            guard.tray_handles.clone(),
        )
    };

    if theme_changed || height_changed {
        if let Some(window) = app.get_webview_window("main") {
            if theme_changed {
                apply_window_theme_effects(&window, &cleaned_settings.theme);
            }
            if height_changed {
                apply_window_height_preset(&window, &cleaned_settings.window_height_preset);
                let resolved_rect = resolve_tray_rect(&app, None);
                position_flyout_window(&window, resolved_rect);
            }
        }
    }

    if path_changed {
        invalidate_cli_cache();
        let cfg_for_diag = cleaned_settings.clone();
        if let Ok(diags) =
            tokio::task::spawn_blocking(move || collect_cli_diagnostics(&cfg_for_diag)).await
        {
            let mut guard = state.inner.lock().await;
            guard.cli_diagnostics = diags;
        }
    }
    update_tray_appearance(
        &app,
        &providers_snapshot,
        &manual_snapshot,
        &cleaned_settings,
        &tray_handles,
    );
    if should_repoll {
        state.poll_trigger.notify_one();
    }

    Ok(state.build_payload(&app).await)
}

#[tauri::command]
async fn set_claude_bridge(app: AppHandle, enabled: bool) -> Result<DashboardPayload, String> {
    if enabled {
        install_bridge_plugin()?;
    } else {
        remove_bridge_plugin()?;
    }
    let state = app.state::<AppState>();
    {
        let mut guard = state.inner.lock().await;
        guard.claude_bridge_installed_cache = enabled;
    }
    if enabled {
        state.watcher_trigger.notify_one();
    }
    Ok(poll_single_provider(&app, "claude").await)
}

#[tauri::command]
async fn clear_usage_history(app: AppHandle) -> Result<DashboardPayload, String> {
    let state = app.state::<AppState>();
    let _write_guard = state.write_lock.lock().await;
    let (storage, clear_seq) = {
        let guard = state.inner.lock().await;
        let seq = guard.storage.next_history_seq();
        (guard.storage.clone(), seq)
    };
    storage.clear_history_async(clear_seq).await?;

    {
        let mut guard = state.inner.lock().await;
        if !guard.history.is_empty() {
            guard.last_cleared_history = Some(std::mem::take(&mut guard.history));
        }
        guard.cached_burn_rates.clear();
        guard.revision = guard.revision.wrapping_add(1);
    }

    Ok(state.build_payload(&app).await)
}

#[tauri::command]
async fn restore_usage_history(app: AppHandle) -> Result<DashboardPayload, String> {
    let state = app.state::<AppState>();
    let _write_guard = state.write_lock.lock().await;
    let (storage, restore_seq, to_restore) = {
        let mut guard = state.inner.lock().await;
        let seq = guard.storage.next_history_seq();
        (guard.storage.clone(), seq, guard.last_cleared_history.take())
    };
    if let Some(hist) = to_restore {
        storage.save_history_async(restore_seq, hist.clone()).await?;
        let mut guard = state.inner.lock().await;
        guard.cached_burn_rates = compute_burn_rates(&hist);
        guard.history = hist;
        guard.revision = guard.revision.wrapping_add(1);
    }
    Ok(state.build_payload(&app).await)
}

#[tauri::command]
async fn play_test_sound(
    app: AppHandle,
    style: Option<String>,
    volume: Option<u8>,
    cue: Option<String>,
) -> Result<(), String> {
    let state = app.state::<AppState>();
    let (default_style, default_vol) = {
        let guard = state.inner.lock().await;
        (
            guard.settings.notification_sound_style.clone(),
            guard.settings.notification_sound_volume,
        )
    };
    let resolved_style = style.unwrap_or(default_style);
    let resolved_vol = volume.unwrap_or(default_vol).clamp(10, 100);
    let resolved_cue = match cue.as_deref() {
        Some("reset") => SoundCue::ResetReminder,
        Some("urgent") => SoundCue::ResetUrgent,
        Some("warn") => SoundCue::LowQuotaWarn,
        Some("critical") => SoundCue::LowQuotaCritical,
        _ => SoundCue::Test,
    };

    play_notification_sound(&resolved_style, resolved_cue, resolved_vol);
    Ok(())
}

#[tauri::command]
async fn send_test_notification(app: AppHandle, kind: Option<String>) -> Result<(), String> {
    let state = app.state::<AppState>();
    let settings = {
        let guard = state.inner.lock().await;
        guard.settings.clone()
    };

    if kind.as_deref() == Some("reset") {
        dispatch_notification(
            &app,
            "12 Hours Before Reset: AI Arsenal Preview",
            "Coding agents still have unused weekly quota · hourly reminders active for the final 12h. Click to inspect.",
            Some(SoundCue::ResetReminder),
            &settings,
        )
    } else {
        dispatch_notification(
            &app,
            "AI Arsenal Alert Test",
            "Tray notifications, reset reminders, and sound alerts are active and ready.",
            Some(SoundCue::Test),
            &settings,
        )
    }
}

#[tauri::command]
fn is_window_visible(app: AppHandle) -> bool {
    app.get_webview_window("main")
        .and_then(|win| win.is_visible().ok())
        .unwrap_or(false)
}

#[tauri::command]
fn hide_window(app: AppHandle) {
    hide_flyout(&app);
}

#[tauri::command]
async fn quit_app(app: AppHandle) {
    cleanup_sound();
    shutdown_codex_client().await;
    app.exit(0);
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let app = tauri::Builder::default()
        .plugin(tauri_plugin_single_instance::init(|app, _args, _cwd| {
            show_flyout(app, None);
        }))
        .plugin(tauri_plugin_notification::init())
        .plugin(tauri_plugin_autostart::init(
            MacosLauncher::LaunchAgent,
            Some(vec!["--minimized"]),
        ))
        .plugin(tauri_plugin_global_shortcut::Builder::new().build())
        .setup(|app| {
            #[cfg(target_os = "macos")]
            {
                // Run as a pure menu bar utility without cluttering the macOS Dock
                app.set_activation_policy(tauri::ActivationPolicy::Accessory);

                // Register standard macOS Edit submenu so Cmd+C/V/X/A/Z work inside
                // WKWebView inputs even when running as an Accessory menu bar app.
                let edit_menu = Submenu::with_items(
                    app,
                    "Edit",
                    true,
                    &[
                        &PredefinedMenuItem::undo(app, None)?,
                        &PredefinedMenuItem::redo(app, None)?,
                        &PredefinedMenuItem::separator(app)?,
                        &PredefinedMenuItem::cut(app, None)?,
                        &PredefinedMenuItem::copy(app, None)?,
                        &PredefinedMenuItem::paste(app, None)?,
                        &PredefinedMenuItem::select_all(app, None)?,
                    ],
                )?;
                let app_menu = Menu::with_items(app, &[&edit_menu])?;
                let _ = app.set_menu(app_menu);
            }

            let app_data_dir = app
                .path()
                .app_data_dir()
                .expect("failed to resolve app data dir");
            let storage = AppStorage::new(app_data_dir);
            let app_state = AppState::new(storage);
            let (
                initial_shortcut,
                initial_notifications_on,
                initial_sound_on,
                initial_reset_reminders_on,
                initial_snoozed,
                initial_theme,
                initial_height_preset,
                initial_warn_pct,
                initial_crit_pct,
            ) = {
                let inner = app_state.inner.blocking_lock();
                (
                    inner.settings.global_shortcut.clone(),
                    inner.settings.notifications_enabled,
                    inner.settings.notification_sound_enabled,
                    inner.settings.reset_reminders_enabled,
                    is_snoozed(&inner.settings, Utc::now()),
                    inner.settings.theme.clone(),
                    inner.settings.window_height_preset.clone(),
                    inner.settings.warn_threshold_pct,
                    inner.settings.critical_threshold_pct,
                )
            };

            let _ = app.notification().register_action_types(vec![
                ActionType::builder(ACTION_TYPE_QUOTA_ALERT)
                    .actions(vec![Action::builder("open", "Open AI Arsenal").build()])
                    .build(),
            ]);

            let handle_for_notif = app.handle().clone();
            let _ = app.notification().on_action(move |performed| {
                if performed.action_id() == "tap" || performed.action_id() == "open" {
                    let main_handle = handle_for_notif.clone();
                    let _ = handle_for_notif.run_on_main_thread(move || {
                        show_flyout(&main_handle, None);
                    });
                }
            });

            let autostart_checked = app.autolaunch().is_enabled().unwrap_or(false);

            let summary_item = MenuItem::with_id(
                app,
                MENU_SUMMARY,
                "Live Quota: Loading...",
                false,
                None::<&str>,
            )?;
            let reset_watch_item = MenuItem::with_id(
                app,
                MENU_RESET_WATCH,
                "Reset Watch: Checking...",
                false,
                None::<&str>,
            )?;
            let sep0 = PredefinedMenuItem::separator(app)?;
            let open_item =
                MenuItem::with_id(app, MENU_OPEN, "Open AI Arsenal", true, None::<&str>)?;
            let refresh_item =
                MenuItem::with_id(app, MENU_REFRESH, "Refresh Now", true, None::<&str>)?;
            let sep1 = PredefinedMenuItem::separator(app)?;
            let notifications_item = CheckMenuItem::with_id(
                app,
                MENU_NOTIFICATIONS,
                "Desktop Notifications",
                true,
                initial_notifications_on,
                None::<&str>,
            )?;
            let sound_item = CheckMenuItem::with_id(
                app,
                MENU_SOUND,
                "Notification Sound",
                true,
                initial_sound_on,
                None::<&str>,
            )?;
            let reset_reminders_item = CheckMenuItem::with_id(
                app,
                MENU_RESET_REMINDERS,
                "Reset Reminders (24h / 12h / Hourly)",
                true,
                initial_reset_reminders_on,
                None::<&str>,
            )?;
            let snooze_item = CheckMenuItem::with_id(
                app,
                MENU_SNOOZE,
                "Snooze Alerts (2h)",
                true,
                initial_snoozed,
                None::<&str>,
            )?;
            let autostart_label = if cfg!(target_os = "windows") {
                "Start with Windows"
            } else {
                "Start at Login"
            };
            let autostart_item = CheckMenuItem::with_id(
                app,
                MENU_AUTOSTART,
                autostart_label,
                true,
                autostart_checked,
                None::<&str>,
            )?;
            let sep2 = PredefinedMenuItem::separator(app)?;
            let quit_item =
                MenuItem::with_id(app, MENU_QUIT, "Quit AI Arsenal", true, None::<&str>)?;

            {
                let mut inner = app_state.inner.blocking_lock();
                inner.autostart_enabled_cache = Some(autostart_checked);
                inner.autostart_menu_item = Some(autostart_item.clone());
                inner.tray_handles = TrayMenuHandles {
                    summary_item: Some(summary_item.clone()),
                    reset_item: Some(reset_watch_item.clone()),
                    notifications_item: Some(notifications_item.clone()),
                    sound_item: Some(sound_item.clone()),
                    reset_reminders_item: Some(reset_reminders_item.clone()),
                    snooze_item: Some(snooze_item.clone()),
                };
            }
            app.manage(app_state);

            let menu = Menu::with_items(
                app,
                &[
                    &summary_item,
                    &reset_watch_item,
                    &sep0,
                    &open_item,
                    &refresh_item,
                    &sep1,
                    &notifications_item,
                    &sound_item,
                    &reset_reminders_item,
                    &snooze_item,
                    &autostart_item,
                    &sep2,
                    &quit_item,
                ],
            )?;

            let autostart_item_handle = autostart_item.clone();

            TrayIconBuilder::with_id(TRAY_ID)
                .icon(render_quota_tray_icon(
                    None,
                    false,
                    false,
                    initial_warn_pct,
                    initial_crit_pct,
                ))
                .tooltip("AI Arsenal — Monitoring Antigravity, Codex & Claude")
                .menu(&menu)
                .show_menu_on_left_click(false)
                .on_menu_event(move |app, event| match event.id.as_ref() {
                    MENU_OPEN => show_flyout(app, None),
                    MENU_REFRESH => {
                        let handle = app.clone();
                        tauri::async_runtime::spawn(async move {
                            let _ = poll_once(&handle).await;
                        });
                    }
                    MENU_NOTIFICATIONS => {
                        let handle = app.clone();
                        tauri::async_runtime::spawn(async move {
                            let state = handle.state::<AppState>();
                            let _write_guard = state.write_lock.lock().await;
                            let (storage, next_settings) = {
                                let guard = state.inner.lock().await;
                                let mut next = guard.settings.clone();
                                next.notifications_enabled = !next.notifications_enabled;
                                (guard.storage.clone(), next)
                            };
                            if storage.save_settings_async(next_settings.clone()).await.is_err() {
                                return;
                            }
                            let (providers_snapshot, manual_snapshot, tray_handles, wake_poll) = {
                                let mut guard = state.inner.lock().await;
                                guard.settings = next_settings.clone();
                                guard.revision = guard.revision.wrapping_add(1);
                                (
                                    guard.providers.clone(),
                                    guard.manual_services.clone(),
                                    guard.tray_handles.clone(),
                                    next_settings.notifications_enabled,
                                )
                            };
                            update_tray_appearance(
                                &handle,
                                &providers_snapshot,
                                &manual_snapshot,
                                &next_settings,
                                &tray_handles,
                            );
                            if wake_poll {
                                state.poll_trigger.notify_one();
                            }
                            let payload = state.build_payload(&handle).await;
                            let _ = handle.emit(EVENT_STATE_UPDATED, &payload);
                        });
                    }
                    MENU_SOUND => {
                        let handle = app.clone();
                        tauri::async_runtime::spawn(async move {
                            let state = handle.state::<AppState>();
                            let _write_guard = state.write_lock.lock().await;
                            let (storage, next_settings) = {
                                let guard = state.inner.lock().await;
                                let mut next = guard.settings.clone();
                                next.notification_sound_enabled = !next.notification_sound_enabled;
                                (guard.storage.clone(), next)
                            };
                            if storage.save_settings_async(next_settings.clone()).await.is_err() {
                                return;
                            }
                            let (providers_snapshot, manual_snapshot, tray_handles) = {
                                let mut guard = state.inner.lock().await;
                                guard.settings = next_settings.clone();
                                guard.revision = guard.revision.wrapping_add(1);
                                (
                                    guard.providers.clone(),
                                    guard.manual_services.clone(),
                                    guard.tray_handles.clone(),
                                )
                            };
                            update_tray_appearance(
                                &handle,
                                &providers_snapshot,
                                &manual_snapshot,
                                &next_settings,
                                &tray_handles,
                            );
                            let payload = state.build_payload(&handle).await;
                            let _ = handle.emit(EVENT_STATE_UPDATED, &payload);
                        });
                    }
                    MENU_RESET_REMINDERS => {
                        let handle = app.clone();
                        tauri::async_runtime::spawn(async move {
                            let state = handle.state::<AppState>();
                            let _write_guard = state.write_lock.lock().await;
                            let (storage, next_settings) = {
                                let guard = state.inner.lock().await;
                                let mut next = guard.settings.clone();
                                next.reset_reminders_enabled = !next.reset_reminders_enabled;
                                (guard.storage.clone(), next)
                            };
                            if storage.save_settings_async(next_settings.clone()).await.is_err() {
                                return;
                            }
                            let (providers_snapshot, manual_snapshot, tray_handles, wake_poll) = {
                                let mut guard = state.inner.lock().await;
                                guard.settings = next_settings.clone();
                                guard.revision = guard.revision.wrapping_add(1);
                                (
                                    guard.providers.clone(),
                                    guard.manual_services.clone(),
                                    guard.tray_handles.clone(),
                                    next_settings.notifications_enabled
                                        && next_settings.reset_reminders_enabled,
                                )
                            };
                            update_tray_appearance(
                                &handle,
                                &providers_snapshot,
                                &manual_snapshot,
                                &next_settings,
                                &tray_handles,
                            );
                            if wake_poll {
                                state.poll_trigger.notify_one();
                            }
                            let payload = state.build_payload(&handle).await;
                            let _ = handle.emit(EVENT_STATE_UPDATED, &payload);
                        });
                    }
                    MENU_SNOOZE => {
                        let handle = app.clone();
                        tauri::async_runtime::spawn(async move {
                            let state = handle.state::<AppState>();
                            let currently_snoozed = {
                                let guard = state.inner.lock().await;
                                is_snoozed(&guard.settings, Utc::now())
                            };
                            let hours = if currently_snoozed { None } else { Some(2) };
                            if let Ok(payload) = snooze_alerts(handle.clone(), hours).await {
                                let _ = handle.emit(EVENT_STATE_UPDATED, &payload);
                            }
                        });
                    }
                    MENU_AUTOSTART => {
                        let currently = app.autolaunch().is_enabled().unwrap_or(false);
                        let next = !currently;
                        let res = if next {
                            app.autolaunch().enable()
                        } else {
                            app.autolaunch().disable()
                        };
                        if res.is_ok() {
                            let _ = autostart_item_handle.set_checked(next);
                            let handle = app.clone();
                            tauri::async_runtime::spawn(async move {
                                let state = handle.state::<AppState>();
                                {
                                    let mut guard = state.inner.lock().await;
                                    guard.autostart_enabled_cache = Some(next);
                                    guard.revision = guard.revision.wrapping_add(1);
                                }
                                let payload = state.build_payload(&handle).await;
                                let _ = handle.emit(EVENT_STATE_UPDATED, &payload);
                            });
                        }
                    }
                    MENU_QUIT => {
                        let handle = app.clone();
                        tauri::async_runtime::spawn(async move {
                            cleanup_sound();
                            shutdown_codex_client().await;
                            handle.exit(0);
                        });
                    }
                    _ => {}
                })
                .on_tray_icon_event(|tray, event| {
                    if let TrayIconEvent::Click {
                        button: MouseButton::Left,
                        button_state: MouseButtonState::Up,
                        rect,
                        ..
                    } = event
                    {
                        let handle = tray.app_handle().clone();
                        tauri::async_runtime::spawn(async move {
                            // Suppress bounce-reopen if clicking the tray icon just blurred & hid the flyout
                            let recently_blur_hidden = {
                                let state = handle.state::<AppState>();
                                let mut guard = state.inner.lock().await;
                                let hit = guard
                                    .last_blur_hide_at
                                    .map(|t| t.elapsed() < Duration::from_millis(260))
                                    .unwrap_or(false);
                                if hit {
                                    guard.last_blur_hide_at = None;
                                }
                                hit
                            };
                            if !recently_blur_hidden {
                                let main_handle = handle.clone();
                                let _ = handle.run_on_main_thread(move || {
                                    toggle_flyout(&main_handle, Some(rect));
                                });
                            }
                        });
                    }
                })
                .build(app)?;

            if let Some(window) = app.get_webview_window("main") {
                apply_windows11_rounded_corners(&window);
                apply_window_theme_effects(&window, &initial_theme);
                apply_window_height_preset(&window, &initial_height_preset);

                #[cfg(target_os = "macos")]
                {
                    let _ = window.set_visible_on_all_workspaces(true);
                }

                let app_handle = app.handle().clone();
                window.on_window_event(move |event| match event {
                    WindowEvent::CloseRequested { api, .. } => {
                        api.prevent_close();
                        hide_flyout(&app_handle);
                    }
                    WindowEvent::Focused(false) => {
                        let app_clone = app_handle.clone();
                        tauri::async_runtime::spawn(async move {
                            let state = app_clone.state::<AppState>();
                            if state.dialog_open.load(Ordering::Acquire) {
                                return;
                            }
                            let should_hide = {
                                let mut guard = state.inner.lock().await;
                                if !guard.settings.pin_window {
                                    guard.last_blur_hide_at = Some(Instant::now());
                                    true
                                } else {
                                    false
                                }
                            };
                            if should_hide {
                                let main_handle = app_clone.clone();
                                let _ = app_clone.run_on_main_thread(move || {
                                    hide_flyout(&main_handle);
                                });
                            }
                        });
                    }
                    _ => {}
                });
            }

            // Register global shortcut (best-effort; never fail app boot if shortcut is taken)
            let _ = register_global_shortcut(app.handle(), initial_shortcut.as_deref());

            let launched_minimized = std::env::args().any(|a| a == "--minimized");
            if !launched_minimized {
                show_flyout(app.handle(), None);
            }

            spawn_background_poller(app.handle().clone());

            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            get_dashboard_state,
            refresh_now,
            refresh_provider,
            validate_cli_path,
            browse_cli_path,
            browse_backup_json,
            update_settings,
            snooze_alerts,
            set_autostart,
            upsert_manual_service,
            update_manual_service_value,
            reorder_manual_services,
            delete_manual_service,
            restore_manual_service,
            set_manual_api_key,
            sync_manual_service_now,
            export_backup_json,
            export_backup_to_downloads,
            import_backup_json,
            set_claude_bridge,
            clear_usage_history,
            restore_usage_history,
            play_test_sound,
            send_test_notification,
            is_window_visible,
            hide_window,
            quit_app
        ])
        .build(tauri::generate_context!())
        .expect("error while building AI Arsenal");

    app.run(|app_handle, event| match event {
        RunEvent::Exit => {
            cleanup_sound();
            shutdown_codex_client_sync();
        }
        #[cfg(target_os = "macos")]
        RunEvent::Reopen {
            has_visible_windows: false,
            ..
        } => {
            show_flyout(app_handle, None);
        }
        _ => {}
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sanitize_backup_rejects_unsupported_version() {
        let backup = BackupPayload {
            version: 99,
            exported_at: Utc::now().to_rfc3339(),
            settings: AppSettings::default(),
            manual_services: Vec::new(),
        };
        assert!(sanitize_backup_payload(backup).is_err());
    }

    #[test]
    fn sanitize_backup_clamps_and_deduplicates_services() {
        let svc = ManualService {
            id: "dup-id".to_string(),
            name: "  Cursor  ".to_string(),
            subtitle: "Pro".to_string(),
            icon_key: "terminal".to_string(),
            accent_color: "#06b6d4".to_string(),
            unit: "invalid_unit".to_string(),
            display_mode: "bogus".to_string(),
            current_value: 9999.0,
            max_value: -50.0,
            reset_label: None,
            reset_cadence: None,
            next_reset_at: None,
            auto_reset_enabled: false,
            api_provider: None,
            has_api_key: false,
            last_sync_error: None,
            notes: "".to_string(),
            alert_below_pct: Some(250),
            updated_at: "".to_string(),
        };
        let empty_name = ManualService {
            name: "   ".to_string(),
            ..svc.clone()
        };
        let backup = BackupPayload {
            version: 1,
            exported_at: Utc::now().to_rfc3339(),
            settings: AppSettings {
                poll_interval_secs: 2,
                warn_threshold_pct: 10,
                critical_threshold_pct: 40,
                theme: "unknown-theme".to_string(),
                ..AppSettings::default()
            },
            manual_services: vec![svc.clone(), svc, empty_name],
        };

        let (settings, services) = sanitize_backup_payload(backup).unwrap();
        assert_eq!(settings.poll_interval_secs, 15);
        assert_eq!(settings.critical_threshold_pct, 9);
        assert_eq!(settings.theme, "obsidian");
        assert_eq!(settings.notification_sound_style, "chime");
        assert_eq!(settings.notification_sound_volume, 75);
        assert!(settings.reset_reminders_enabled);
        assert_eq!(services.len(), 2);
        assert_ne!(services[0].id, services[1].id);
        assert_eq!(services[0].name, "Cursor");
        assert_eq!(services[0].unit, "percent");
        assert_eq!(services[0].display_mode, "remaining");
        assert!((services[0].max_value - 1.0).abs() < 0.001);
        assert!((services[0].current_value - 1.0).abs() < 0.001);
        assert_eq!(services[0].alert_below_pct, Some(95));
    }

    #[test]
    fn clean_settings_sanitizes_sound_and_reset_reminder_options() {
        let dirty = AppSettings {
            notification_sound_style: "invalid-style".to_string(),
            notification_sound_volume: 0,
            reset_reminder_min_remaining_pct: 250,
            warn_threshold_pct: 1,
            critical_threshold_pct: 5,
            hidden_providers: vec![
                "antigravity".to_string(),
                "codex".to_string(),
                "claude".to_string(),
            ],
            ..AppSettings::default()
        };
        let cleaned = clean_settings(dirty);
        assert_eq!(cleaned.notification_sound_style, "chime");
        assert_eq!(cleaned.notification_sound_volume, 10);
        assert_eq!(cleaned.reset_reminder_min_remaining_pct, 95);
        assert_eq!(cleaned.warn_threshold_pct, 2);
        assert_eq!(cleaned.critical_threshold_pct, 1);
        assert_eq!(cleaned.hidden_providers.len(), 2);
        assert!(!cleaned.hidden_providers.contains(&"antigravity".to_string()));
    }

    #[test]
    fn sanitize_bounds_guards_non_finite_floats() {
        assert_eq!(sanitize_bounds(f64::NAN, f64::INFINITY), (0.0, 100.0));
        assert_eq!(sanitize_bounds(f64::INFINITY, 50.0), (0.0, 50.0));
        assert_eq!(sanitize_bounds(-10.0, -5.0), (0.0, 1.0));
        assert_eq!(sanitize_bounds(250.0, 100.0), (100.0, 100.0));
    }
}
