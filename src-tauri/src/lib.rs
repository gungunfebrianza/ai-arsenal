mod models;
mod monitor;
mod providers;
mod sound;
mod storage;
mod tray_icon;

use std::io::Write;
use std::time::{Duration, Instant};

use chrono::Utc;
#[cfg(target_os = "macos")]
use tauri::menu::Submenu;
use tauri::menu::{CheckMenuItem, Menu, MenuItem, PredefinedMenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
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
};
use crate::monitor::{
    check_manual_service_alert, dispatch_notification, evaluate_manual_reminders_now, poll_once,
    poll_single_provider, spawn_background_poller, sync_on_flyout_open, update_tray_appearance,
    AppState, TrayMenuHandles, ACTION_TYPE_QUOTA_ALERT, EVENT_STATE_UPDATED,
    EVENT_VISIBILITY_CHANGED, TRAY_ID,
};
use crate::providers::claude::{install_bridge_plugin, remove_bridge_plugin};
use crate::providers::codex::{shutdown_codex_client, shutdown_codex_client_sync};
use crate::providers::{collect_cli_diagnostics, invalidate_cli_cache};
use crate::sound::{cleanup_sound, play_notification_sound, SoundCue};
use crate::storage::AppStorage;
use crate::tray_icon::render_quota_tray_icon;

const MENU_SUMMARY: &str = "summary";
const MENU_RESET_WATCH: &str = "reset_watch";
const MENU_OPEN: &str = "open";
const MENU_REFRESH: &str = "refresh";
const MENU_NOTIFICATIONS: &str = "notifications";
const MENU_SOUND: &str = "sound";
const MENU_RESET_REMINDERS: &str = "reset_reminders";
const MENU_AUTOSTART: &str = "autostart";
const MENU_QUIT: &str = "quit";

/// Applies hardware-accelerated Windows 11 rounded corners (`DWMWCP_ROUND = 2`),
/// native DWM dark/light chrome, theme-matched border color, and optional Windows 11
/// Acrylic backdrop (`DWMSBT_TRANSIENTWINDOW = 3`) to our frameless tray flyout HWND.
/// Safely no-ops on older Windows versions.
#[cfg(target_os = "windows")]
fn apply_windows11_theme_chrome(window: &WebviewWindow, resolved_theme: &str, acrylic: bool) {
    #[repr(C)]
    struct Margins {
        cx_left_width: i32,
        cx_right_width: i32,
        cy_top_height: i32,
        cy_bottom_height: i32,
    }

    #[link(name = "dwmapi")]
    extern "system" {
        fn DwmSetWindowAttribute(
            hwnd: isize,
            dw_attribute: u32,
            pv_attribute: *const std::ffi::c_void,
            cb_attribute: u32,
        ) -> i32;
        fn DwmExtendFrameIntoClientArea(hwnd: isize, p_mar_inset: *const Margins) -> i32;
    }

    if let Ok(hwnd) = window.hwnd() {
        const DWMWA_USE_IMMERSIVE_DARK_MODE: u32 = 20;
        const DWMWA_WINDOW_CORNER_PREFERENCE: u32 = 33;
        const DWMWA_BORDER_COLOR: u32 = 34;
        const DWMWA_SYSTEMBACKDROP_TYPE: u32 = 38;
        const DWMWCP_ROUND: u32 = 2;
        const DWMSBT_NONE: u32 = 1;
        const DWMSBT_TRANSIENTWINDOW: u32 = 3;

        let is_light = resolved_theme == "light";
        let dark_mode: u32 = if is_light { 0 } else { 1 };
        // COLORREF format: 0x00BBGGRR
        let border_color: u32 = match resolved_theme {
            "light" => 0x00E2_D8_CB,    // crisp slate hairline
            "midnight" => 0x006A_3A_2B, // deep indigo hairline
            "glass" => 0x006E_52_36,    // frosted steel-cyan rim
            "cyber" => 0x00B8_36_8E,    // neon violet-magenta rim
            _ => 0x0033_27_1E,          // obsidian slate rim
        };
        let acrylic_active = acrylic && matches!(resolved_theme, "glass" | "cyber");
        let backdrop_type: u32 = if acrylic_active {
            DWMSBT_TRANSIENTWINDOW
        } else {
            DWMSBT_NONE
        };

        // Enable WebView2 alpha channel when Acrylic is active so Windows 11 backdrop shows through
        let bg = if acrylic_active {
            tauri::window::Color(0, 0, 0, 0)
        } else if is_light {
            tauri::window::Color(243, 246, 251, 255)
        } else {
            tauri::window::Color(11, 14, 20, 255)
        };
        let _ = window.set_background_color(Some(bg));

        // Extend DWM glass sheet across frameless client area when Acrylic is active;
        // restore 1px bottom margin when off to preserve native drop shadow without halo.
        let margins = if acrylic_active {
            Margins {
                cx_left_width: -1,
                cx_right_width: -1,
                cy_top_height: -1,
                cy_bottom_height: -1,
            }
        } else {
            Margins {
                cx_left_width: 0,
                cx_right_width: 0,
                cy_top_height: 0,
                cy_bottom_height: 1,
            }
        };

        unsafe {
            let _ = DwmExtendFrameIntoClientArea(hwnd.0 as isize, &margins);
            let _ = DwmSetWindowAttribute(
                hwnd.0 as isize,
                DWMWA_WINDOW_CORNER_PREFERENCE,
                (&DWMWCP_ROUND as *const u32).cast(),
                std::mem::size_of::<u32>() as u32,
            );
            let _ = DwmSetWindowAttribute(
                hwnd.0 as isize,
                DWMWA_USE_IMMERSIVE_DARK_MODE,
                (&dark_mode as *const u32).cast(),
                std::mem::size_of::<u32>() as u32,
            );
            let _ = DwmSetWindowAttribute(
                hwnd.0 as isize,
                DWMWA_BORDER_COLOR,
                (&border_color as *const u32).cast(),
                std::mem::size_of::<u32>() as u32,
            );
            let _ = DwmSetWindowAttribute(
                hwnd.0 as isize,
                DWMWA_SYSTEMBACKDROP_TYPE,
                (&backdrop_type as *const u32).cast(),
                std::mem::size_of::<u32>() as u32,
            );
        }
    }
}

#[cfg(not(target_os = "windows"))]
fn apply_windows11_theme_chrome(_window: &WebviewWindow, _resolved_theme: &str, _acrylic: bool) {}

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

    let anchor_point: Option<(i32, i32)> = tray_rect.and_then(|r| {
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
        // Guard against degenerate (0,0,0,0) rects returned by Windows 11 tray overflow popup
        if px == 0 && py == 0 && sw == 0 && sh == 0 {
            return None;
        }
        Some((px + sw / 2, py + sh / 2))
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

fn clean_settings(mut settings: AppSettings) -> AppSettings {
    settings.poll_interval_secs = settings.poll_interval_secs.clamp(15, 3600);
    settings.warn_threshold_pct = settings.warn_threshold_pct.clamp(1, 95);
    settings.critical_threshold_pct = settings
        .critical_threshold_pct
        .clamp(1, settings.warn_threshold_pct);
    settings.notification_sound_volume = settings.notification_sound_volume.clamp(10, 100);
    settings.reset_reminder_min_remaining_pct =
        settings.reset_reminder_min_remaining_pct.clamp(1, 95);
    if !matches!(
        settings.notification_sound_style.as_str(),
        "chime" | "ping" | "radar" | "system"
    ) {
        settings.notification_sound_style = "chime".to_string();
    }
    if !matches!(
        settings.theme.as_str(),
        "obsidian" | "midnight" | "glass" | "cyber" | "light" | "system"
    ) {
        settings.theme = "obsidian".to_string();
    }
    settings
}

fn is_safe_http_url(trimmed: &str) -> bool {
    if !(trimmed.starts_with("https://") || trimmed.starts_with("http://")) {
        return false;
    }
    if trimmed.chars().any(|c| c.is_control() || c.is_whitespace() || c == '"') {
        return false;
    }
    let after_scheme = trimmed
        .strip_prefix("https://")
        .or_else(|| trimmed.strip_prefix("http://"))
        .unwrap_or("");
    let host = after_scheme.split(['/', '?', '#']).next().unwrap_or("");
    !host.is_empty() && host.contains('.')
}

fn sanitize_dashboard_url(raw: Option<String>) -> Option<String> {
    let trimmed = raw?.trim().to_string();
    if trimmed.is_empty() {
        return None;
    }
    if is_safe_http_url(&trimmed) {
        Some(trimmed)
    } else {
        None
    }
}

fn sanitize_lead_hours(hours: u8) -> u8 {
    if hours >= 72 {
        72
    } else if hours >= 48 {
        48
    } else {
        24
    }
}

fn current_month_key() -> String {
    chrono::Local::now().format("%Y-%m").to_string()
}

fn accumulate_monthly_spend(svc: &mut ManualService, prev_val: f64, next_val: f64) {
    let month_key = current_month_key();
    if svc.spent_month_key.as_deref() != Some(month_key.as_str()) {
        svc.spent_this_month = 0.0;
        svc.spent_month_key = Some(month_key);
    }
    let spent_delta = if svc.display_mode == "used" {
        (next_val - prev_val).max(0.0)
    } else {
        (prev_val - next_val).max(0.0)
    };
    if spent_delta > 0.0 && spent_delta.is_finite() {
        svc.spent_this_month = ((svc.spent_this_month + spent_delta) * 100.0).round() / 100.0;
    }
}

fn sanitize_reset_at(raw: Option<String>) -> Option<String> {
    let trimmed = raw?.trim().to_string();
    if trimmed.is_empty() {
        return None;
    }
    if let Ok(dt) = chrono::DateTime::parse_from_rfc3339(&trimmed) {
        return Some(dt.with_timezone(&Utc).to_rfc3339());
    }
    // Accept YYYY-MM-DD from HTML date inputs, anchored to local end-of-day (23:59)
    if let Ok(date) = chrono::NaiveDate::parse_from_str(&trimmed, "%Y-%m-%d") {
        if let Some(naive_dt) = date.and_hms_opt(23, 59, 0) {
            if let Some(local_dt) = naive_dt.and_local_timezone(chrono::Local).earliest() {
                return Some(local_dt.with_timezone(&Utc).to_rfc3339());
            }
            return Some(naive_dt.and_utc().to_rfc3339());
        }
    }
    None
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
        svc.reset_at = sanitize_reset_at(svc.reset_at);
        svc.reminder_lead_hours = sanitize_lead_hours(svc.reminder_lead_hours);
        svc.dashboard_url = sanitize_dashboard_url(svc.dashboard_url);
        svc.stale_checkin_days = svc.stale_checkin_days.filter(|&d| d > 0).map(|d| d.min(90));
        if !svc.spent_this_month.is_finite() || svc.spent_this_month < 0.0 {
            svc.spent_this_month = 0.0;
        }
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

    let (providers_snapshot, manual_snapshot, should_repoll, path_changed, tray_handles) = {
        let mut guard = state.inner.lock().await;
        let reminder_activated =
            (!guard.settings.notifications_enabled && cleaned.notifications_enabled)
                || (!guard.settings.reset_reminders_enabled && cleaned.reset_reminders_enabled)
                || (cleaned.reset_reminder_min_remaining_pct
                    < guard.settings.reset_reminder_min_remaining_pct);
        let paths_changed = cleaned.agy_path_override != guard.settings.agy_path_override
            || cleaned.codex_path_override != guard.settings.codex_path_override;
        let api_keys_changed = cleaned.deepseek_api_key != guard.settings.deepseek_api_key
            || cleaned.openrouter_api_key != guard.settings.openrouter_api_key;
        let needs_poll = cleaned.poll_interval_secs != guard.settings.poll_interval_secs
            || paths_changed
            || api_keys_changed
            || reminder_activated;

        guard.settings = cleaned.clone();
        guard.revision = guard.revision.wrapping_add(1);
        (
            guard.providers.clone(),
            guard.manual_services.clone(),
            needs_poll,
            paths_changed,
            guard.tray_handles.clone(),
        )
    };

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
    let (storage, services_to_save, saved_svc, reset_schedule_changed) = {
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
        let reset_at = sanitize_reset_at(input.reset_at);
        let remind_before_reset = input.remind_before_reset;
        let reminder_lead_hours = sanitize_lead_hours(input.reminder_lead_hours);
        let dashboard_url = sanitize_dashboard_url(input.dashboard_url);
        let stale_checkin_days = input
            .stale_checkin_days
            .filter(|&d| d > 0)
            .map(|d| d.min(90));
        let auto_renew_prompt = input.auto_renew_prompt;

        let mut next_services = guard.manual_services.clone();
        let mut reset_schedule_changed = false;
        let saved_svc = if let Some(ref existing_id) = input.id {
            if let Some(existing) = next_services.iter_mut().find(|s| s.id == *existing_id) {
                let prev_val = existing.current_value;
                let same_unit = existing.unit == unit;
                let same_mode = existing.display_mode == display_mode;
                if existing.reset_at != reset_at
                    || existing.reminder_lead_hours != reminder_lead_hours
                    || (!existing.remind_before_reset && remind_before_reset)
                {
                    reset_schedule_changed = true;
                }
                existing.name = trimmed_name;
                existing.subtitle = subtitle;
                existing.icon_key = input.icon_key;
                existing.accent_color = input.accent_color;
                existing.unit = unit;
                existing.display_mode = display_mode;
                existing.current_value = cur_val;
                existing.max_value = max_val;
                existing.reset_label = reset_label;
                existing.reset_at = reset_at;
                existing.remind_before_reset = remind_before_reset;
                existing.reminder_lead_hours = reminder_lead_hours;
                existing.dashboard_url = dashboard_url;
                existing.stale_checkin_days = stale_checkin_days;
                existing.auto_renew_prompt = auto_renew_prompt;
                if input.reset_spent_this_month || !same_unit {
                    existing.spent_this_month = 0.0;
                    existing.spent_month_key = Some(current_month_key());
                } else if same_mode {
                    accumulate_monthly_spend(existing, prev_val, cur_val);
                }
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
                reset_at,
                remind_before_reset,
                reminder_lead_hours,
                dashboard_url,
                stale_checkin_days,
                auto_renew_prompt,
                spent_this_month: 0.0,
                spent_month_key: Some(current_month_key()),
                notes: input.notes,
                alert_below_pct: alert_pct,
                updated_at: now,
            };
            next_services.push(created.clone());
            Some(created)
        };
        (
            guard.storage.clone(),
            next_services,
            saved_svc,
            reset_schedule_changed,
        )
    };

    if saved_svc.is_some() {
        storage
            .save_manual_services_async(services_to_save.clone())
            .await?;

        let (providers_snap, manual_snap, settings_snap, tray_handles, reminders_to_persist) = {
            let mut guard = state.inner.lock().await;
            guard.manual_services = services_to_save;
            guard.revision = guard.revision.wrapping_add(1);
            let mut reminders_to_persist = None;
            if let Some(ref svc) = saved_svc {
                if reset_schedule_changed
                    && guard
                        .reset_reminders_sent
                        .remove(&format!("manual:{}", svc.id))
                        .is_some()
                {
                    reminders_to_persist = Some(guard.reset_reminders_sent.clone());
                }
                let settings_clone = guard.settings.clone();
                check_manual_service_alert(&app, svc, &settings_clone, &mut guard.alert_levels_sent);
            }
            (
                guard.providers.clone(),
                guard.manual_services.clone(),
                guard.settings.clone(),
                guard.tray_handles.clone(),
                reminders_to_persist,
            )
        };
        if let Some(rem) = reminders_to_persist {
            let _ = storage.save_reset_reminder_state_async(rem).await;
        }
        update_tray_appearance(
            &app,
            &providers_snap,
            &manual_snap,
            &settings_snap,
            &tray_handles,
        );
        // Immediately fire reset reminder if saved reset_at is already inside its lead window
        evaluate_manual_reminders_now(&app).await;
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
            let prev_val = svc.current_value;
            let (cur_val, max_val) = sanitize_bounds(current_value, svc.max_value);
            svc.max_value = max_val;
            svc.current_value = cur_val;
            accumulate_monthly_spend(svc, prev_val, cur_val);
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

        let (
            providers_snap,
            manual_snap,
            settings_snap,
            tray_handles,
            reminders_to_save,
            checkins_to_save,
        ) = {
            let mut guard = state.inner.lock().await;
            guard.manual_services = services_to_save;
            let key = format!("manual:{}", id);
            guard.alert_levels_sent.remove(&key);
            let rem_removed = guard.reset_reminders_sent.remove(&key).is_some();
            let chk_removed = guard.stale_checkins_sent.remove(&id).is_some();
            guard.revision = guard.revision.wrapping_add(1);
            (
                guard.providers.clone(),
                guard.manual_services.clone(),
                guard.settings.clone(),
                guard.tray_handles.clone(),
                rem_removed.then(|| guard.reset_reminders_sent.clone()),
                chk_removed.then(|| guard.stale_checkins_sent.clone()),
            )
        };
        if let Some(rem) = reminders_to_save {
            let _ = storage.save_reset_reminder_state_async(rem).await;
        }
        if let Some(chk) = checkins_to_save {
            let _ = storage.save_stale_checkins_async(chk).await;
        }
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
async fn export_backup_json(app: AppHandle) -> Result<String, String> {
    let state = app.state::<AppState>();
    let guard = state.inner.lock().await;
    // Never export local API secrets into plain-text JSON backup files or clipboard
    let mut safe_settings = guard.settings.clone();
    safe_settings.deepseek_api_key = None;
    safe_settings.openrouter_api_key = None;
    let backup = BackupPayload {
        version: 1,
        exported_at: Utc::now().to_rfc3339(),
        settings: safe_settings,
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
        let mut last_err = None;
        for attempt in 0..4 {
            match std::fs::rename(&tmp_path, &target_path) {
                Ok(()) => return Ok(target_path.display().to_string()),
                Err(e) => {
                    last_err = Some(e);
                    if attempt < 3 {
                        std::thread::sleep(std::time::Duration::from_millis(15 * (attempt + 1)));
                    }
                }
            }
        }
        let _ = std::fs::remove_file(&tmp_path);
        Err(last_err
            .map(|e| e.to_string())
            .unwrap_or_else(|| "Failed to save backup file".to_string()))
    })
    .await
    .map_err(|e| format!("Backup export task failed: {}", e))?
}

#[tauri::command]
async fn import_backup_json(app: AppHandle, json_text: String) -> Result<DashboardPayload, String> {
    let backup: BackupPayload = serde_json::from_str(&json_text)
        .map_err(|e| format!("Invalid AI Arsenal backup JSON: {}", e))?;
    let (mut cleaned_settings, cleaned_services) = sanitize_backup_payload(backup)?;

    let state = app.state::<AppState>();
    let _write_guard = state.write_lock.lock().await;
    let (prev_settings, storage) = {
        let guard = state.inner.lock().await;
        (guard.settings.clone(), guard.storage.clone())
    };
    // Preserve existing local API keys when importing a redacted backup
    if cleaned_settings.deepseek_api_key.is_none() {
        cleaned_settings.deepseek_api_key = prev_settings.deepseek_api_key.clone();
    }
    if cleaned_settings.openrouter_api_key.is_none() {
        cleaned_settings.openrouter_api_key = prev_settings.openrouter_api_key.clone();
    }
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
        tray_handles,
        reminders_to_save,
        checkins_to_save,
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
        let api_keys_changed = cleaned_settings.deepseek_api_key != guard.settings.deepseek_api_key
            || cleaned_settings.openrouter_api_key != guard.settings.openrouter_api_key;
        let needs_poll = cleaned_settings.poll_interval_secs != guard.settings.poll_interval_secs
            || paths_changed
            || api_keys_changed
            || reminder_activated;

        let valid_raw_ids: std::collections::HashSet<String> =
            cleaned_services.iter().map(|s| s.id.clone()).collect();

        guard.settings = cleaned_settings.clone();
        guard.manual_services = cleaned_services;
        // Prune alert, reminder, and check-in state for any manual services that no longer exist
        guard
            .alert_levels_sent
            .retain(|k, _| !k.starts_with("manual:") || valid_manual_keys.contains(k));
        let rem_before = guard.reset_reminders_sent.len();
        guard
            .reset_reminders_sent
            .retain(|k, _| !k.starts_with("manual:") || valid_manual_keys.contains(k));
        let chk_before = guard.stale_checkins_sent.len();
        guard
            .stale_checkins_sent
            .retain(|k, _| valid_raw_ids.contains(k));
        guard.revision = guard.revision.wrapping_add(1);
        (
            guard.providers.clone(),
            guard.manual_services.clone(),
            needs_poll,
            paths_changed,
            guard.tray_handles.clone(),
            (guard.reset_reminders_sent.len() != rem_before)
                .then(|| guard.reset_reminders_sent.clone()),
            (guard.stale_checkins_sent.len() != chk_before)
                .then(|| guard.stale_checkins_sent.clone()),
        )
    };

    if let Some(rem) = reminders_to_save {
        let _ = storage.save_reset_reminder_state_async(rem).await;
    }
    if let Some(chk) = checkins_to_save {
        let _ = storage.save_stale_checkins_async(chk).await;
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
    evaluate_manual_reminders_now(&app).await;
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
        guard.history.clear();
        guard.cached_burn_rates.clear();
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
fn set_window_theme(app: AppHandle, resolved_theme: String, acrylic: Option<bool>) {
    if let Some(window) = app.get_webview_window("main") {
        apply_windows11_theme_chrome(&window, &resolved_theme, acrylic.unwrap_or(false));
    }
}

#[tauri::command]
fn set_mini_mode(app: AppHandle, enabled: bool, height_px: Option<f64>) {
    if let Some(window) = app.get_webview_window("main") {
        let target_h = if enabled {
            height_px.unwrap_or(196.0).clamp(172.0, 310.0)
        } else {
            660.0
        };
        let _ = window.set_size(LogicalSize::new(440.0, target_h));
        let resolved_rect = resolve_tray_rect(&app, None);
        position_flyout_window(&window, resolved_rect);
    }
}

#[tauri::command]
fn open_external_url(url: String) -> Result<(), String> {
    let trimmed = url.trim();
    if !is_safe_http_url(trimmed) {
        return Err("Only valid http:// or https:// URLs are supported.".to_string());
    }
    #[cfg(target_os = "windows")]
    {
        // Invoke Win32 ShellExecuteW directly — avoids cmd.exe shell parsing of `&`, `|`, `^`, `%`
        #[link(name = "shell32")]
        extern "system" {
            fn ShellExecuteW(
                hwnd: isize,
                lp_operation: *const u16,
                lp_file: *const u16,
                lp_parameters: *const u16,
                lp_directory: *const u16,
                n_show_cmd: i32,
            ) -> isize;
        }
        const SW_SHOWNORMAL: i32 = 1;
        let op: Vec<u16> = "open\0".encode_utf16().collect();
        let target: Vec<u16> = trimmed.encode_utf16().chain(std::iter::once(0)).collect();
        let rc = unsafe {
            ShellExecuteW(
                0,
                op.as_ptr(),
                target.as_ptr(),
                std::ptr::null(),
                std::ptr::null(),
                SW_SHOWNORMAL,
            )
        };
        if rc <= 32 {
            return Err(format!("Failed to open browser (Win32 code {}).", rc));
        }
    }
    #[cfg(target_os = "macos")]
    {
        std::process::Command::new("open")
            .arg(trimmed)
            .spawn()
            .map_err(|e| format!("Failed to open browser: {}", e))?;
    }
    #[cfg(all(not(target_os = "windows"), not(target_os = "macos")))]
    {
        std::process::Command::new("xdg-open")
            .arg(trimmed)
            .spawn()
            .map_err(|e| format!("Failed to open browser: {}", e))?;
    }
    Ok(())
}

#[tauri::command]
async fn set_blur_hide_suppressed(app: AppHandle, suppressed: bool) {
    let state = app.state::<AppState>();
    let mut guard = state.inner.lock().await;
    guard.suppress_blur_hide_until = if suppressed {
        Some(Instant::now() + Duration::from_secs(90))
    } else {
        None
    };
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
                initial_theme,
                initial_acrylic,
                initial_notifications_on,
                initial_sound_on,
                initial_reset_reminders_on,
            ) = {
                let inner = app_state.inner.blocking_lock();
                (
                    inner.settings.global_shortcut.clone(),
                    inner.settings.theme.clone(),
                    inner.settings.windows_acrylic,
                    inner.settings.notifications_enabled,
                    inner.settings.notification_sound_enabled,
                    inner.settings.reset_reminders_enabled,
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
                    &autostart_item,
                    &sep2,
                    &quit_item,
                ],
            )?;

            let autostart_item_handle = autostart_item.clone();

            TrayIconBuilder::with_id(TRAY_ID)
                .icon(render_quota_tray_icon(None, false, false))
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
                apply_windows11_theme_chrome(&window, &initial_theme, initial_acrylic);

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
                    WindowEvent::Focused(true) => {
                        let app_clone = app_handle.clone();
                        tauri::async_runtime::spawn(async move {
                            let state = app_clone.state::<AppState>();
                            let mut guard = state.inner.lock().await;
                            guard.suppress_blur_hide_until = None;
                        });
                    }
                    WindowEvent::Focused(false) => {
                        let app_clone = app_handle.clone();
                        tauri::async_runtime::spawn(async move {
                            let should_hide = {
                                let state = app_clone.state::<AppState>();
                                let mut guard = state.inner.lock().await;
                                let suppressed = guard
                                    .suppress_blur_hide_until
                                    .map(|until| Instant::now() < until)
                                    .unwrap_or(false);
                                if !suppressed {
                                    guard.suppress_blur_hide_until = None;
                                }
                                if !guard.settings.pin_window && !suppressed {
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
            update_settings,
            set_autostart,
            upsert_manual_service,
            update_manual_service_value,
            reorder_manual_services,
            delete_manual_service,
            export_backup_json,
            export_backup_to_downloads,
            import_backup_json,
            set_claude_bridge,
            clear_usage_history,
            play_test_sound,
            send_test_notification,
            is_window_visible,
            set_window_theme,
            set_mini_mode,
            open_external_url,
            set_blur_hide_suppressed,
            hide_window,
            quit_app
        ])
        .build(tauri::generate_context!())
        .expect("error while building AI Arsenal");

    #[allow(unused_variables)]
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
            reset_at: None,
            remind_before_reset: true,
            reminder_lead_hours: 24,
            dashboard_url: None,
            stale_checkin_days: None,
            auto_renew_prompt: true,
            spent_this_month: 0.0,
            spent_month_key: None,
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
        assert_eq!(settings.critical_threshold_pct, 10);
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
            ..AppSettings::default()
        };
        let cleaned = clean_settings(dirty);
        assert_eq!(cleaned.notification_sound_style, "chime");
        assert_eq!(cleaned.notification_sound_volume, 10);
        assert_eq!(cleaned.reset_reminder_min_remaining_pct, 95);
    }

    #[test]
    fn sanitize_bounds_guards_non_finite_floats() {
        assert_eq!(sanitize_bounds(f64::NAN, f64::INFINITY), (0.0, 100.0));
        assert_eq!(sanitize_bounds(f64::INFINITY, 50.0), (0.0, 50.0));
        assert_eq!(sanitize_bounds(-10.0, -5.0), (0.0, 1.0));
        assert_eq!(sanitize_bounds(250.0, 100.0), (100.0, 100.0));
    }

    #[test]
    fn safe_http_url_accepts_query_ampersands_and_rejects_injection_or_schemes() {
        assert!(is_safe_http_url(
            "https://console.anthropic.com/settings/billing?org=123&tab=credits"
        ));
        assert!(is_safe_http_url("http://localhost.localdomain/test"));
        assert!(!is_safe_http_url("javascript:alert(1)"));
        assert!(!is_safe_http_url("file:///C:/Windows/System32/calc.exe"));
        assert!(!is_safe_http_url("https://example.com \" && calc.exe"));
        assert!(!is_safe_http_url("https://example.com\ncalc.exe"));
    }
}
