mod logging;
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
use tauri::menu::{CheckMenuItem, IsMenuItem, Menu, MenuItem, PredefinedMenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
#[cfg(target_os = "macos")]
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
    AppSettings, BackupPayload, BackupPreview, DashboardPayload, HistoryPoint, ManualService, ManualServiceInput,
    PathValidationResult,
};
use crate::monitor::{ImportUndo, 
    accumulate_monthly_spend, check_manual_service_alert, current_month_key,
    dispatch_notification, evaluate_manual_reminders_now, is_snoozed, local_reset_day, poll_once,
    poll_single_provider, purge_deleted_service_keys, renew_service, schedule_key_cleanup,
    spawn_background_poller, sync_manual_service_by_id,
    sync_on_flyout_open, update_tray_appearance, AppState, TrayMenuHandles,
    ACTION_TYPE_QUOTA_ALERT, EVENT_STATE_UPDATED, EVENT_VISIBILITY_CHANGED, TRAY_ID,
};
use crate::providers::balances::{LIVE_DEEPSEEK_KEY_ID, LIVE_OPENROUTER_KEY_ID};
use crate::providers::claude::{
    flush_jsonl_cache, install_bridge_plugin, remove_bridge_plugin,
};
use crate::providers::codex::{shutdown_codex_client, shutdown_codex_client_sync};
use crate::providers::manual_sync::{delete_api_key, has_api_key, store_api_key};
use crate::providers::{
    collect_cli_diagnostics, expand_tilde, format_display_path, invalidate_cli_cache,
    is_executable_file,
};
use crate::sound::{cleanup_sound, play_notification_sound, SoundCue};
use crate::storage::{bucket_history, compute_burn_rates, AppStorage};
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

fn apply_window_theme_effects(window: &WebviewWindow, theme: &str, windows_acrylic: bool) {
    #[cfg(target_os = "macos")]
    {
        let _ = windows_acrylic;
        if theme == "glass" {
            let effects = EffectsBuilder::new()
                .effect(Effect::HudWindow)
                .state(EffectState::Active)
                .radius(12.0)
                .build();
            let _ = window.set_effects(effects);
        } else {
            let _ = window.set_effects(None);
        }
    }
    #[cfg(target_os = "windows")]
    {
        apply_windows11_theme_chrome(window, theme, windows_acrylic);
    }
    #[cfg(not(any(target_os = "macos", target_os = "windows")))]
    {
        let _ = (window, theme, windows_acrylic);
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
    set_flyout_height(window, height_for_preset(preset));
}

const FLYOUT_WIDTH: f64 = 440.0;
/// The height last asked for, in logical pixels.
static FLYOUT_HEIGHT: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(660);

fn set_flyout_height(window: &WebviewWindow, height: f64) {
    FLYOUT_HEIGHT.store(height.round() as u32, Ordering::Release);
    let _ = window.set_size(LogicalSize::new(FLYOUT_WIDTH, height));
}

/// Logical size to place the flyout by. GTK reports a tiny placeholder size until
/// the window has been on screen once, which would put it past the screen edge.
fn flyout_size_or_requested(reported: Option<(f64, f64)>, requested_height: f64) -> (f64, f64) {
    reported
        .filter(|(w, _)| *w >= FLYOUT_WIDTH - 1.0)
        .unwrap_or((FLYOUT_WIDTH, requested_height))
}

/// Detects Windows 11+ (build >= 22000) accurately via `ntdll!RtlGetVersion`.
/// On Windows 10 (e.g. 19045), Win11 DWM Acrylic / rounded-corner attributes are
/// unavailable or stutter in DWM, so we skip them cleanly for crisp 100Hz rendering.
#[cfg(target_os = "windows")]
pub(crate) fn is_windows11_or_newer() -> bool {
    use std::sync::OnceLock;
    static IS_WIN11: OnceLock<bool> = OnceLock::new();
    *IS_WIN11.get_or_init(|| {
        #[repr(C)]
        struct RtlOsVersionInfoW {
            dw_os_version_info_size: u32,
            dw_major_version: u32,
            dw_minor_version: u32,
            dw_build_number: u32,
            dw_platform_id: u32,
            sz_csd_version: [u16; 128],
        }
        #[link(name = "ntdll")]
        extern "system" {
            fn RtlGetVersion(lp_version_information: *mut RtlOsVersionInfoW) -> i32;
        }
        let mut info = RtlOsVersionInfoW {
            dw_os_version_info_size: std::mem::size_of::<RtlOsVersionInfoW>() as u32,
            dw_major_version: 0,
            dw_minor_version: 0,
            dw_build_number: 0,
            dw_platform_id: 0,
            sz_csd_version: [0; 128],
        };
        let status = unsafe { RtlGetVersion(&mut info) };
        status == 0 && (info.dw_major_version > 10 || info.dw_build_number >= 22_000)
    })
}

#[cfg(not(target_os = "windows"))]
pub(crate) fn is_windows11_or_newer() -> bool {
    false
}

/// Trims the current process's idle working set on Windows after hiding to the tray.
#[cfg(target_os = "windows")]
fn trim_process_working_set() {
    #[link(name = "kernel32")]
    extern "system" {
        fn GetCurrentProcess() -> isize;
        fn SetProcessWorkingSetSizeEx(
            h_process: isize,
            dw_minimum_working_set_size: usize,
            dw_maximum_working_set_size: usize,
            flags: u32,
        ) -> i32;
    }
    unsafe {
        let _ = SetProcessWorkingSetSizeEx(GetCurrentProcess(), usize::MAX, usize::MAX, 0);
    }
}

/// Switches WebView2 between active normal mode and low-memory suspended tray-idle mode
/// using `ICoreWebView2_19::SetMemoryUsageTargetLevel` + `ICoreWebView2_3::TrySuspend`/`Resume`.
#[cfg(target_os = "windows")]
fn set_webview_idle_mode(window: &WebviewWindow, suspend: bool) {
    use webview2_com::Microsoft::Web::WebView2::Win32::{
        ICoreWebView2_19, ICoreWebView2_3, COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_LOW,
        COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_NORMAL,
    };
    use webview2_com::TrySuspendCompletedHandler;
    use windows_core::Interface;

    let _ = window.with_webview(move |platform_webview| unsafe {
        let controller = platform_webview.controller();
        let Ok(core) = controller.CoreWebView2() else {
            return;
        };

        if suspend {
            if let Ok(wv19) = core.cast::<ICoreWebView2_19>() {
                let _ = wv19.SetMemoryUsageTargetLevel(
                    COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_LOW,
                );
            }
            if let Ok(wv3) = core.cast::<ICoreWebView2_3>() {
                let handler = TrySuspendCompletedHandler::create(Box::new(|_hr, _ok| Ok(())));
                let _ = wv3.TrySuspend(&handler);
            }
        } else {
            if let Ok(wv3) = core.cast::<ICoreWebView2_3>() {
                let _ = wv3.Resume();
            }
            if let Ok(wv19) = core.cast::<ICoreWebView2_19>() {
                let _ = wv19.SetMemoryUsageTargetLevel(
                    COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_NORMAL,
                );
            }
        }
    });

    if suspend {
        trim_process_working_set();
    }
}

#[cfg(not(target_os = "windows"))]
fn set_webview_idle_mode(_window: &WebviewWindow, _suspend: bool) {}

fn schedule_idle_suspend(app: &AppHandle, delay_secs: u64) {
    let state = app.state::<AppState>();
    let gen = state.suspend_gen.fetch_add(1, Ordering::AcqRel) + 1;
    let handle = app.clone();
    tauri::async_runtime::spawn(async move {
        tokio::time::sleep(Duration::from_secs(delay_secs)).await;
        let state = handle.state::<AppState>();
        if state.window_visible.load(Ordering::Acquire)
            || state.suspend_gen.load(Ordering::Acquire) != gen
        {
            return;
        }
        let main_handle = handle.clone();
        let _ = handle.run_on_main_thread(move || {
            let state = main_handle.state::<AppState>();
            if state.window_visible.load(Ordering::Acquire)
                || state.suspend_gen.load(Ordering::Acquire) != gen
            {
                return;
            }
            if let Some(window) = main_handle.get_webview_window("main") {
                set_webview_idle_mode(&window, true);
            }
        });
    });
}

/// Applies hardware-accelerated Windows 11 rounded corners (`DWMWCP_ROUND = 2`),
/// native DWM dark/light chrome, theme-matched border color, and optional Windows 11
/// Acrylic backdrop (`DWMSBT_TRANSIENTWINDOW = 3`) to our frameless tray flyout HWND.
/// On Windows 10 (build < 22000), skips Win11-only attributes & Acrylic to avoid DWM stutter.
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

        let is_win11 = is_windows11_or_newer();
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
        let acrylic_active = is_win11 && acrylic && matches!(resolved_theme, "glass" | "cyber");
        let backdrop_type: u32 = if acrylic_active {
            DWMSBT_TRANSIENTWINDOW
        } else {
            DWMSBT_NONE
        };

        // Enable WebView2 alpha channel ONLY when Win11 Acrylic is active; keep opaque on Win10
        // so DirectComposition avoids per-pixel alpha blending overhead on every frame.
        let bg = if acrylic_active {
            tauri::window::Color(0, 0, 0, 0)
        } else if is_light {
            tauri::window::Color(243, 246, 251, 255)
        } else {
            tauri::window::Color(11, 14, 20, 255)
        };
        let _ = window.set_background_color(Some(bg));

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
                DWMWA_USE_IMMERSIVE_DARK_MODE,
                (&dark_mode as *const u32).cast(),
                std::mem::size_of::<u32>() as u32,
            );
            if is_win11 {
                let _ = DwmSetWindowAttribute(
                    hwnd.0 as isize,
                    DWMWA_WINDOW_CORNER_PREFERENCE,
                    (&DWMWCP_ROUND as *const u32).cast(),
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
    let reported = window
        .outer_size()
        .ok()
        .map(|sz| (sz.width as f64 / fallback_scale, sz.height as f64 / fallback_scale));
    let (logical_w, logical_h) = flyout_size_or_requested(
        reported,
        f64::from(FLYOUT_HEIGHT.load(Ordering::Acquire)),
    );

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

        let top_inset = work_area.position.y - monitor.position().y;
        let bottom_inset = monitor.size().height as i32 - work_area.size.height as i32 - top_inset;

        // Detect top-docked taskbar / macOS menu bar vs bottom-docked taskbar. GNOME doesn't
        // tell apps where their tray icon is, so there the side with the panel decides.
        let is_top_taskbar = anchor_point
            .map(|(_, ay)| ay < work_area.position.y + (work_area.size.height as i32) / 2)
            .unwrap_or(cfg!(target_os = "macos") || top_inset > bottom_inset);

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
        let state = app.state::<AppState>();
        state.suspend_gen.fetch_add(1, Ordering::AcqRel);
        state.window_visible.store(true, Ordering::Release);
        set_webview_idle_mode(&window, false);
        let resolved_rect = resolve_tray_rect(app, tray_rect);
        position_flyout_window(&window, resolved_rect);
        let _ = window.show();
        // X11 window managers may place a window themselves the first time it appears
        #[cfg(target_os = "linux")]
        position_flyout_window(&window, resolved_rect);
        let _ = window.unminimize();
        let _ = window.set_focus();
        let _ = app.emit(EVENT_VISIBILITY_CHANGED, true);
        sync_on_flyout_open(app.clone());
    }
}

fn hide_flyout(app: &AppHandle) {
    if let Some(window) = app.get_webview_window("main") {
        let state = app.state::<AppState>();
        state.window_visible.store(false, Ordering::Release);
        let _ = app.emit(EVENT_VISIBILITY_CHANGED, false);
        let _ = window.hide();
        schedule_idle_suspend(app, 4);
    }
}

/// Toggles the flyout, except when this same click or key press already hid it.
/// Clicking the tray icon takes focus from the flyout, and so does X11 when it
/// grabs the keyboard for a global shortcut. Without this check the flyout would
/// hide on blur and then open again straight away.
fn toggle_flyout_unless_just_hidden(app: &AppHandle, tray_rect: Option<Rect>) {
    let handle = app.clone();
    tauri::async_runtime::spawn(async move {
        let just_hidden = {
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
        if !just_hidden {
            let main_handle = handle.clone();
            let _ = handle.run_on_main_thread(move || toggle_flyout(&main_handle, tray_rect));
        }
    });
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
            toggle_flyout_unless_just_hidden(app_handle, None);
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

/// Opens a native Win32 file picker via `comdlg32.dll!GetOpenFileNameW` (< 10 ms,
/// zero PowerShell / .NET CLR cold-start overhead).
#[cfg(target_os = "windows")]
fn windows_open_file_dialog(title: &str, filter_pairs: &[(&str, &str)]) -> Option<String> {
    use std::ffi::OsString;
    use std::os::windows::ffi::OsStringExt;
    use std::ptr;

    #[repr(C)]
    struct OpenFileNameW {
        l_struct_size: u32,
        hwnd_owner: isize,
        h_instance: isize,
        lpstr_filter: *const u16,
        lpstr_custom_filter: *mut u16,
        n_max_cust_filter: u32,
        n_filter_index: u32,
        lpstr_file: *mut u16,
        n_max_file: u32,
        lpstr_file_title: *mut u16,
        n_max_file_title: u32,
        lpstr_initial_dir: *const u16,
        lpstr_title: *const u16,
        flags: u32,
        n_file_offset: u16,
        n_file_extension: u16,
        lpstr_def_ext: *const u16,
        l_cust_data: isize,
        lpfn_hook: isize,
        lp_template_name: *const u16,
        pv_reserved: *mut std::ffi::c_void,
        dw_reserved: u32,
        flags_ex: u32,
    }

    #[link(name = "comdlg32")]
    extern "system" {
        fn GetOpenFileNameW(lpofn: *mut OpenFileNameW) -> i32;
    }

    const OFN_PATHMUSTEXIST: u32 = 0x0000_0800;
    const OFN_FILEMUSTEXIST: u32 = 0x0000_1000;
    const OFN_NOCHANGEDIR: u32 = 0x0000_0008;
    const OFN_EXPLORER: u32 = 0x0008_0000;

    let mut filter_utf16: Vec<u16> = Vec::new();
    for (desc, pattern) in filter_pairs {
        filter_utf16.extend(desc.encode_utf16());
        filter_utf16.push(0);
        filter_utf16.extend(pattern.encode_utf16());
        filter_utf16.push(0);
    }
    filter_utf16.push(0);

    let title_utf16: Vec<u16> = title.encode_utf16().chain(std::iter::once(0)).collect();
    let mut file_buf = vec![0u16; 32_768];

    let mut ofn = OpenFileNameW {
        l_struct_size: std::mem::size_of::<OpenFileNameW>() as u32,
        hwnd_owner: 0,
        h_instance: 0,
        lpstr_filter: filter_utf16.as_ptr(),
        lpstr_custom_filter: ptr::null_mut(),
        n_max_cust_filter: 0,
        n_filter_index: 1,
        lpstr_file: file_buf.as_mut_ptr(),
        n_max_file: file_buf.len() as u32,
        lpstr_file_title: ptr::null_mut(),
        n_max_file_title: 0,
        lpstr_initial_dir: ptr::null(),
        lpstr_title: title_utf16.as_ptr(),
        flags: OFN_PATHMUSTEXIST | OFN_FILEMUSTEXIST | OFN_NOCHANGEDIR | OFN_EXPLORER,
        n_file_offset: 0,
        n_file_extension: 0,
        lpstr_def_ext: ptr::null(),
        l_cust_data: 0,
        lpfn_hook: 0,
        lp_template_name: ptr::null(),
        pv_reserved: ptr::null_mut(),
        dw_reserved: 0,
        flags_ex: 0,
    };

    let ok = unsafe { GetOpenFileNameW(&mut ofn) };
    if ok == 0 {
        return None;
    }
    let nul_pos = file_buf
        .iter()
        .position(|&c| c == 0)
        .unwrap_or(file_buf.len());
    if nul_pos == 0 {
        return None;
    }
    let chosen = OsString::from_wide(&file_buf[..nul_pos])
        .to_string_lossy()
        .trim()
        .to_string();
    (!chosen.is_empty()).then_some(chosen)
}

/// Asks for a file with the desktop's own dialog tool: Zenity on GNOME, KDialog on KDE.
#[cfg(not(any(target_os = "macos", target_os = "windows")))]
fn linux_open_file_dialog(title: &str, pattern: Option<&str>) -> Result<Option<String>, String> {
    let mut zenity = vec![
        "--file-selection".to_string(),
        format!("--title={}", title),
    ];
    let mut kdialog = vec![
        "--title".to_string(),
        title.to_string(),
        "--getopenfilename".to_string(),
        ".".to_string(),
    ];
    if let Some(pattern) = pattern {
        zenity.push(format!("--file-filter={}", pattern));
        kdialog.push(pattern.to_string());
    }
    for (program, args) in [("zenity", zenity), ("kdialog", kdialog)] {
        match std::process::Command::new(program).args(&args).output() {
            Ok(out) if out.status.success() => {
                let path = String::from_utf8_lossy(&out.stdout).trim_end().to_string();
                return Ok((!path.is_empty()).then_some(path));
            }
            // Cancelled
            Ok(_) => return Ok(None),
            // Not installed, so try the next one
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
            Err(e) => return Err(format!("Unable to open the file picker: {}", e)),
        }
    }
    Err("No file picker found. Install zenity, or type the path instead.".to_string())
}

/// GNOME's 12/24-hour clock setting. Web views only know the language's default.
pub(crate) fn desktop_uses_24h_clock() -> Option<bool> {
    #[cfg(target_os = "linux")]
    {
        static CLOCK: std::sync::OnceLock<Option<bool>> = std::sync::OnceLock::new();
        *CLOCK.get_or_init(|| {
            let out = std::process::Command::new("gsettings")
                .args(["get", "org.gnome.desktop.interface", "clock-format"])
                .output()
                .ok()?;
            match String::from_utf8_lossy(&out.stdout).trim() {
                "'24h'" => Some(true),
                "'12h'" => Some(false),
                _ => None,
            }
        })
    }
    #[cfg(not(target_os = "linux"))]
    None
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
            Ok(windows_open_file_dialog(
                "Select CLI executable",
                &[
                    ("Executables (*.exe;*.cmd;*.bat)", "*.exe;*.cmd;*.bat"),
                    ("All files (*.*)", "*.*"),
                ],
            ))
        }
        #[cfg(not(any(target_os = "macos", target_os = "windows")))]
        {
            linux_open_file_dialog("Select CLI executable", None)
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
                windows_open_file_dialog(
                    "Select AI Arsenal backup JSON",
                    &[("JSON backups (*.json)", "*.json"), ("All files (*.*)", "*.*")],
                )
            }
            #[cfg(not(any(target_os = "macos", target_os = "windows")))]
            {
                linux_open_file_dialog("Select AI Arsenal backup JSON", Some("*.json"))?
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
        "obsidian" | "midnight" | "glass" | "cyber" | "light" | "system"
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
    let known_cli = ["antigravity", "codex", "claude"];
    let known_hideable = [
        "antigravity",
        "codex",
        "claude",
        "deepseek-api",
        "openrouter-api",
    ];
    let mut normalized_order: Vec<String> = Vec::new();
    for id in &settings.provider_order {
        if known_cli.contains(&id.as_str()) && !normalized_order.contains(id) {
            normalized_order.push(id.clone());
        }
    }
    for k in known_cli {
        if !normalized_order.iter().any(|x| x == k) {
            normalized_order.push(k.to_string());
        }
    }
    settings.provider_order = normalized_order;

    let mut cleaned_hidden: Vec<String> = Vec::new();
    for id in &settings.hidden_providers {
        if known_hideable.contains(&id.as_str()) && !cleaned_hidden.contains(id) {
            cleaned_hidden.push(id.clone());
        }
    }
    // Never allow hiding all known CLI providers (prevents empty infinite-spinner state)
    let hidden_cli_count = cleaned_hidden
        .iter()
        .filter(|id| known_cli.contains(&id.as_str()))
        .count();
    if hidden_cli_count >= known_cli.len() {
        if let Some(first) = settings.provider_order.first() {
            cleaned_hidden.retain(|id| id != first);
        }
    }
    settings.hidden_providers = cleaned_hidden;

    let mut cleaned_muted: Vec<String> = Vec::new();
    for id in &settings.muted_providers {
        if known_cli.contains(&id.as_str()) && !cleaned_muted.contains(id) {
            cleaned_muted.push(id.clone());
        }
    }
    settings.muted_providers = cleaned_muted;

    // Validate tray_metric (EXT-044)
    let metric = settings.tray_metric.trim();
    if metric.is_empty()
        || metric.len() > 80
        || !metric
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '-' | ':'))
    {
        settings.tray_metric = "lowest_all".to_string();
    } else if metric.len() != settings.tray_metric.len() {
        settings.tray_metric = metric.to_string();
    }

    // Validate global_shortcut format (EXT-044)
    settings.global_shortcut = settings
        .global_shortcut
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty() && s.len() <= 64 && !s.chars().any(|c| c.is_control()));

    // Validate & cap snooze_until to at most 24 hours ahead (matches snooze_alerts, EXT-044)
    let now = Utc::now();
    let max_snooze = now + chrono::Duration::hours(24);
    settings.snooze_until = settings
        .snooze_until
        .as_deref()
        .and_then(|raw| chrono::DateTime::parse_from_rfc3339(raw.trim()).ok())
        .map(|dt| dt.with_timezone(&Utc))
        .filter(|dt| *dt > now)
        .map(|dt| dt.min(max_snooze).to_rfc3339());

    // A mute ends with its reset; reject overly long keys
    let now_epoch = now.timestamp();
    settings
        .muted_reset_cycles
        .retain(|k, reset_epoch| !k.is_empty() && k.len() <= 128 && *reset_epoch > now_epoch);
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

/// Single-source sanitizer for persisted/restored/imported Vault cards (EXT-044).
fn sanitize_manual_service(mut svc: ManualService, now: &str) -> Option<ManualService> {
    let name = svc.name.trim().to_string();
    if name.is_empty() {
        return None;
    }
    svc.name = name;
    svc.subtitle = svc.subtitle.trim().to_string();
    svc.unit = sanitize_unit(&svc.unit);
    svc.display_mode = sanitize_display_mode(&svc.display_mode);
    let (cur_val, max_val) = sanitize_bounds(svc.current_value, svc.max_value);
    svc.max_value = max_val;
    svc.current_value = cur_val;
    svc.reset_label = svc
        .reset_label
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty());
    let unified_reset =
        sanitize_reset_at(svc.reset_at).or_else(|| sanitize_reset_at(svc.next_reset_at));
    svc.reset_at = unified_reset.clone();
    svc.next_reset_at = unified_reset;
    svc.reset_anchor_day = svc
        .reset_anchor_day
        .filter(|d| (1..=31).contains(d))
        .or_else(|| local_reset_day(svc.reset_at.as_deref()));
    svc.reminder_lead_hours = sanitize_lead_hours(svc.reminder_lead_hours);
    svc.dashboard_url = sanitize_dashboard_url(svc.dashboard_url);
    svc.stale_checkin_days = svc.stale_checkin_days.filter(|&d| d > 0).map(|d| d.min(90));
    if !svc.spent_this_month.is_finite() || svc.spent_this_month < 0.0 {
        svc.spent_this_month = 0.0;
    }
    svc.reset_cadence = sanitize_cadence(svc.reset_cadence);
    svc.api_provider = sanitize_api_provider(svc.api_provider);
    // Keychain status is always probed on the backend, never trusted from client/file payloads
    svc.has_api_key = false;
    svc.last_sync_error = None;
    svc.alert_below_pct = svc.alert_below_pct.map(|v| v.clamp(1, 95));
    if svc.updated_at.trim().is_empty() {
        svc.updated_at = now.to_string();
    }
    Some(svc)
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

    let mut settings = clean_settings(backup.settings);
    // Keys live in the OS vault; a file can never set or replace them
    settings.deepseek_api_key = None;
    settings.openrouter_api_key = None;
    let mut seen_ids = std::collections::HashSet::new();
    let mut cleaned_services = Vec::with_capacity(backup.manual_services.len());
    let now = Utc::now().to_rfc3339();

    for raw_svc in backup.manual_services {
        let Some(mut svc) = sanitize_manual_service(raw_svc, &now) else {
            continue;
        };
        if svc.id.trim().is_empty() || !seen_ids.insert(svc.id.clone()) {
            svc.id = Uuid::new_v4().to_string();
            seen_ids.insert(svc.id.clone());
        }
        cleaned_services.push(svc);
    }

    Ok((settings, cleaned_services))
}

struct SettingsDiff {
    should_repoll: bool,
    paths_changed: bool,
    theme_changed: bool,
    height_changed: bool,
}

/// Shared change detector for `commit_settings` and `apply_backup` so both stay in sync (EXT-024).
fn diff_settings_change(prev: &AppSettings, next: &AppSettings) -> SettingsDiff {
    let reminder_activated = (!prev.notifications_enabled && next.notifications_enabled)
        || (!prev.reset_reminders_enabled && next.reset_reminders_enabled)
        || (next.reset_reminder_min_remaining_pct < prev.reset_reminder_min_remaining_pct);
    let paths_changed = prev.agy_path_override != next.agy_path_override
        || prev.codex_path_override != next.codex_path_override;
    let visibility_changed = prev.hidden_providers != next.hidden_providers;
    let theme_changed =
        prev.theme != next.theme || prev.windows_acrylic != next.windows_acrylic;
    let height_changed = prev.window_height_preset != next.window_height_preset;
    let should_repoll = prev.poll_interval_secs != next.poll_interval_secs
        || paths_changed
        || visibility_changed
        || reminder_activated;
    SettingsDiff {
        should_repoll,
        paths_changed,
        theme_changed,
        height_changed,
    }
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

/// Merges a partial, camelCase settings object onto `current`.
///
/// Only the keys present in `patch` change, so a write built from a stale UI
/// snapshot can no longer revert fields changed elsewhere (tray menu, snooze,
/// another in-flight edit). Unknown keys and wrongly typed values are rejected
/// instead of being silently ignored; `null` clears an optional field. API keys
/// never travel through settings, so they are rejected too.
fn merge_settings_patch(
    current: &AppSettings,
    patch: serde_json::Map<String, serde_json::Value>,
) -> Result<AppSettings, String> {
    let mut merged = serde_json::to_value(current).map_err(|e| e.to_string())?;
    let fields = merged
        .as_object_mut()
        .ok_or_else(|| "Settings did not serialize to an object".to_string())?;
    for (key, value) in patch {
        if key.ends_with("ApiKey") {
            return Err("API keys are stored in the OS vault, not in settings.".to_string());
        }
        if !fields.contains_key(&key) {
            return Err(format!("Unknown setting: {key}"));
        }
        fields.insert(key, value);
    }
    serde_json::from_value(merged).map_err(|e| format!("Invalid settings patch: {e}"))
}

/// Full replacement of all settings. The bundled UI uses `patch_settings`;
/// this command is kept for compatibility.
#[tauri::command]
async fn update_settings(
    app: AppHandle,
    settings: AppSettings,
) -> Result<DashboardPayload, String> {
    commit_settings(&app, |_| Ok(settings)).await
}

/// Applies only the provided fields on top of the current settings.
#[tauri::command]
async fn patch_settings(
    app: AppHandle,
    patch: serde_json::Map<String, serde_json::Value>,
) -> Result<DashboardPayload, String> {
    commit_settings(&app, |current| merge_settings_patch(current, patch)).await
}

/// Shared settings write path. `build` receives the settings as they are *under
/// `write_lock`*, so every writer starts from the latest committed state.
async fn commit_settings<F>(app: &AppHandle, build: F) -> Result<DashboardPayload, String>
where
    F: FnOnce(&AppSettings) -> Result<AppSettings, String>,
{
    let app = app.clone();
    let state = app.state::<AppState>();
    let _write_guard = state.write_lock.lock().await;

    let (current, storage) = {
        let guard = state.inner.lock().await;
        (guard.settings.clone(), guard.storage.clone())
    };
    let mut cleaned = clean_settings(build(&current)?);
    // The UI never sends API keys. A legacy key that couldn't be moved into the OS vault
    // is still the only copy, so carry it over instead of erasing it.
    cleaned.deepseek_api_key = current.deepseek_api_key.clone();
    cleaned.openrouter_api_key = current.openrouter_api_key.clone();
    let prev_shortcut = current.global_shortcut.clone();
    let shortcut_changed = cleaned.global_shortcut != current.global_shortcut;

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

    let (providers_snapshot, manual_snapshot, diff, tray_handles) = {
        let mut guard = state.inner.lock().await;
        let diff = diff_settings_change(&guard.settings, &cleaned);
        guard.settings = cleaned.clone();
        guard.revision = guard.revision.wrapping_add(1);
        (
            guard.providers.clone(),
            guard.manual_services.clone(),
            diff,
            guard.tray_handles.clone(),
        )
    };

    if diff.theme_changed || diff.height_changed {
        if let Some(window) = app.get_webview_window("main") {
            if diff.theme_changed {
                apply_window_theme_effects(&window, &cleaned.theme, cleaned.windows_acrylic);
            }
            if diff.height_changed {
                apply_window_height_preset(&window, &cleaned.window_height_preset);
                let resolved_rect = resolve_tray_rect(&app, None);
                position_flyout_window(&window, resolved_rect);
            }
        }
    }

    if diff.paths_changed {
        // A corrected path deserves an immediate retry
        state.inner.lock().await.provider_failures.clear();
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
    if diff.should_repoll {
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
        let unified_reset_at = sanitize_reset_at(input.reset_at)
            .or_else(|| sanitize_reset_at(input.next_reset_at));
        let reset_at = unified_reset_at.clone();
        let next_reset_at = unified_reset_at;
        let remind_before_reset = input.remind_before_reset;
        let reminder_lead_hours = sanitize_lead_hours(input.reminder_lead_hours);
        let dashboard_url = sanitize_dashboard_url(input.dashboard_url);
        let stale_checkin_days = input
            .stale_checkin_days
            .filter(|&d| d > 0)
            .map(|d| d.min(90));
        let auto_renew_prompt = input.auto_renew_prompt;
        let reset_cadence = sanitize_cadence(input.reset_cadence);
        let api_provider = sanitize_api_provider(input.api_provider);
        let explicit_anchor = input.reset_anchor_day.filter(|d| (1..=31).contains(d));
        let derived_anchor = explicit_anchor.or_else(|| local_reset_day(reset_at.as_deref()));

        let mut next_services = guard.manual_services.clone();
        let mut reset_schedule_changed = false;
        let saved_svc = if let Some(ref existing_id) = input.id {
            if let Some(existing) = next_services.iter_mut().find(|s| s.id == *existing_id) {
                let prev_val = existing.current_value;
                let same_unit = existing.unit == unit;
                let same_mode = existing.display_mode == display_mode;
                if existing.reset_at != reset_at
                    || existing.next_reset_at != next_reset_at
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
                if explicit_anchor.is_some() || existing.reset_at != reset_at {
                    existing.reset_anchor_day = derived_anchor;
                }
                existing.reset_at = reset_at;
                existing.remind_before_reset = remind_before_reset;
                existing.reminder_lead_hours = reminder_lead_hours;
                existing.dashboard_url = dashboard_url;
                existing.stale_checkin_days = stale_checkin_days;
                existing.auto_renew_prompt = auto_renew_prompt;
                if !same_unit {
                    existing.currency = None;
                }
                if input.reset_spent_this_month || !same_unit {
                    existing.spent_this_month = 0.0;
                    existing.spent_month_key = Some(current_month_key());
                } else if same_mode {
                    accumulate_monthly_spend(existing, prev_val, cur_val);
                }
                existing.reset_cadence = reset_cadence;
                existing.next_reset_at = next_reset_at;
                existing.auto_reset_enabled = input.auto_reset_enabled;
                if existing.api_provider != api_provider {
                    existing.last_sync_error = None;
                    existing.last_synced_at = None;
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
                reset_at,
                remind_before_reset,
                reminder_lead_hours,
                dashboard_url,
                stale_checkin_days,
                auto_renew_prompt,
                spent_this_month: 0.0,
                spent_month_key: Some(current_month_key()),
                reset_cadence,
                next_reset_at,
                auto_reset_enabled: input.auto_reset_enabled,
                api_provider,
                has_api_key: false,
                last_sync_error: None,
                last_synced_at: None,
                currency: None,
                reset_anchor_day: derived_anchor,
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

    if saved_svc.is_none() {
        return Err("Service not found.".to_string());
    }

    storage
        .save_manual_services_async(services_to_save.clone())
        .await?;
    // Only once the card no longer claims a key, so a failed save keeps both
    if let Some(orphan_id) = key_to_delete {
        if let Ok(Err(err)) =
            tokio::task::spawn_blocking(move || delete_api_key(&orphan_id)).await
        {
            logging::log_err("vault", "delete orphaned card api key", err);
        }
    }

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
        if let Err(err) = storage.save_reset_reminder_state_async(rem).await {
            logging::log_err("reminders", "save reset reminder state", err);
        }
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

    state.persist_alert_levels().await;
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

    state.persist_alert_levels().await;
    Ok(state.build_payload(&app).await)
}

/// Refills a card and rolls its reset date to the next cycle.
#[tauri::command]
async fn renew_manual_service(app: AppHandle, id: String) -> Result<DashboardPayload, String> {
    let state = app.state::<AppState>();
    let _write_guard = state.write_lock.lock().await;
    let (storage, services_to_save, renewed) = {
        let guard = state.inner.lock().await;
        let mut next = guard.manual_services.clone();
        let renewed = next.iter_mut().find(|s| s.id == id).map(|svc| {
            renew_service(svc, Utc::now());
            svc.clone()
        });
        (guard.storage.clone(), next, renewed)
    };
    let Some(svc) = renewed else {
        return Err("Service not found.".to_string());
    };
    storage
        .save_manual_services_async(services_to_save.clone())
        .await?;

    let (providers_snap, manual_snap, settings_snap, tray_handles) = {
        let mut guard = state.inner.lock().await;
        guard.manual_services = services_to_save;
        guard.revision = guard.revision.wrapping_add(1);
        let settings_clone = guard.settings.clone();
        check_manual_service_alert(&app, &svc, &settings_clone, &mut guard.alert_levels_sent);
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
    state.persist_alert_levels().await;
    Ok(state.build_payload(&app).await)
}

#[tauri::command]
async fn get_bucket_history(
    app: AppHandle,
    bucket_id: String,
    hours: i64,
) -> Result<Vec<HistoryPoint>, String> {
    let state = app.state::<AppState>();
    let guard = state.inner.lock().await;
    Ok(bucket_history(
        &guard.history,
        &bucket_id,
        hours.clamp(1, 168),
        Utc::now().timestamp_millis(),
    ))
}

#[tauri::command]
async fn dismiss_notices(app: AppHandle) -> Result<DashboardPayload, String> {
    let state = app.state::<AppState>();
    {
        let mut guard = state.inner.lock().await;
        guard.notices.clear();
        guard.revision = guard.revision.wrapping_add(1);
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
    let (storage, services_to_save, existed, had_key) = {
        let guard = state.inner.lock().await;
        let mut next_services = guard.manual_services.clone();
        let before = next_services.len();
        let had_key = next_services
            .iter()
            .any(|s| s.id == id && (s.has_api_key || s.api_provider.is_some()));
        next_services.retain(|s| s.id != id);
        let existed = next_services.len() != before;
        (guard.storage.clone(), next_services, existed, had_key)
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
        if had_key {
            schedule_key_cleanup(&app, vec![id]);
        }
        update_tray_appearance(
            &app,
            &providers_snap,
            &manual_snap,
            &settings_snap,
            &tray_handles,
        );
    }

    state.persist_alert_levels().await;
    Ok(state.build_payload(&app).await)
}

#[tauri::command]
async fn restore_manual_service(
    app: AppHandle,
    service: ManualService,
    index: usize,
) -> Result<DashboardPayload, String> {
    let now = Utc::now().to_rfc3339();
    let mut service = sanitize_manual_service(service, &now)
        .ok_or_else(|| "Cannot restore a service with an empty name.".to_string())?;
    if service.id.trim().is_empty() {
        service.id = Uuid::new_v4().to_string();
    }
    // Check Keychain status off-lock on a blocking pool thread (never trust client has_api_key)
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

    state.persist_alert_levels().await;
    Ok(state.build_payload(&app).await)
}

#[tauri::command]
async fn set_live_api_key(
    app: AppHandle,
    provider: String,
    api_key: String,
) -> Result<DashboardPayload, String> {
    let key_id = match provider.trim() {
        "deepseek" => LIVE_DEEPSEEK_KEY_ID,
        "openrouter" => LIVE_OPENROUTER_KEY_ID,
        other => return Err(format!("Unsupported live balance API provider: {}", other)),
    };
    let stored = tokio::task::spawn_blocking(move || store_api_key(key_id, &api_key))
        .await
        .map_err(|e| format!("Secure vault task failed: {}", e))??;

    let state = app.state::<AppState>();
    let is_deepseek = provider.trim() == "deepseek";
    {
        // Saving or clearing a key replaces any legacy plaintext copy in settings.json
        let _write_guard = state.write_lock.lock().await;
        let (storage, mut next) = {
            let guard = state.inner.lock().await;
            (guard.storage.clone(), guard.settings.clone())
        };
        let legacy = if is_deepseek {
            next.deepseek_api_key.take()
        } else {
            next.openrouter_api_key.take()
        };
        if legacy.is_some() {
            storage.save_settings_async(next.clone()).await?;
            state.inner.lock().await.settings = next;
        }
    }
    {
        let mut guard = state.inner.lock().await;
        if is_deepseek {
            guard.has_deepseek_api_key_cache = stored;
        } else {
            guard.has_openrouter_api_key_cache = stored;
        }
        guard.revision = guard.revision.wrapping_add(1);
    }
    state.poll_trigger.notify_one();
    Ok(state.build_payload(&app).await)
}

#[tauri::command]
async fn set_manual_api_key(
    app: AppHandle,
    service_id: String,
    api_key: String,
) -> Result<DashboardPayload, String> {
    let state = app.state::<AppState>();
    // Scoped: the sync below takes `write_lock` itself and would otherwise wait forever
    let stored = {
        let _write_guard = state.write_lock.lock().await;
        // Look the card up first, so a key is never stored for a card that is gone
        let had_key = {
            let guard = state.inner.lock().await;
            guard
                .manual_services
                .iter()
                .find(|s| s.id == service_id)
                .map(|s| s.has_api_key)
                .ok_or_else(|| "This card no longer exists.".to_string())?
        };
        let sid_clone = service_id.clone();
        let stored = tokio::task::spawn_blocking(move || store_api_key(&sid_clone, &api_key))
            .await
            .map_err(|e| format!("Keychain task failed: {}", e))??;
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
        if let Err(err) = storage
            .save_manual_services_async(services_to_save.clone())
            .await
        {
            // The card still says it has no key, so don't leave a new one behind
            if stored && !had_key {
                let sid = service_id.clone();
                let _ = tokio::task::spawn_blocking(move || delete_api_key(&sid)).await;
            }
            return Err(err);
        }
        {
            let mut guard = state.inner.lock().await;
            guard.manual_services = services_to_save;
            guard.revision = guard.revision.wrapping_add(1);
        }
        stored
    };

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

fn parse_backup(json_text: &str) -> Result<BackupPayload, String> {
    serde_json::from_str(json_text).map_err(|e| format!("Invalid AI Arsenal backup JSON: {}", e))
}

/// A card's user-facing content, without fields that differ on every device or sync.
fn comparable_service(svc: &ManualService) -> serde_json::Value {
    serde_json::to_value(ManualService {
        has_api_key: false,
        last_sync_error: None,
        last_synced_at: None,
        updated_at: String::new(),
        ..svc.clone()
    })
    .unwrap_or_default()
}

fn diff_backup(
    current_settings: &AppSettings,
    current_services: &[ManualService],
    next_settings: &AppSettings,
    next_services: &[ManualService],
    exported_at: String,
) -> BackupPreview {
    let mut preview = BackupPreview {
        exported_at: Some(exported_at).filter(|s| !s.trim().is_empty()),
        added: Vec::new(),
        removed: Vec::new(),
        changed: Vec::new(),
        unchanged_count: 0,
        changed_settings: Vec::new(),
    };
    for next in next_services {
        match current_services.iter().find(|c| c.id == next.id) {
            None => preview.added.push(next.name.clone()),
            Some(cur) if comparable_service(cur) != comparable_service(next) => {
                preview.changed.push(next.name.clone())
            }
            Some(_) => preview.unchanged_count += 1,
        }
    }
    preview.removed = current_services
        .iter()
        .filter(|c| !next_services.iter().any(|n| n.id == c.id))
        .map(|c| c.name.clone())
        .collect();

    let (current, next) = (
        serde_json::to_value(current_settings).unwrap_or_default(),
        serde_json::to_value(next_settings).unwrap_or_default(),
    );
    if let Some(fields) = next.as_object() {
        preview.changed_settings = fields
            .iter()
            // Backups never contain keys, and importing keeps the current ones
            .filter(|(key, _)| !key.ends_with("ApiKey"))
            .filter(|(key, value)| current.get(key.as_str()) != Some(*value))
            .map(|(key, _)| key.clone())
            .collect();
    }
    preview
}

/// Reports what importing a backup would change, without changing anything.
#[tauri::command]
async fn preview_backup_json(app: AppHandle, json_text: String) -> Result<BackupPreview, String> {
    let backup = parse_backup(&json_text)?;
    let exported_at = backup.exported_at.clone();
    let (settings, services) = sanitize_backup_payload(backup)?;
    let state = app.state::<AppState>();
    let guard = state.inner.lock().await;
    Ok(diff_backup(
        &guard.settings,
        &guard.manual_services,
        &settings,
        &services,
        exported_at,
    ))
}

#[tauri::command]
async fn import_backup_json(app: AppHandle, json_text: String) -> Result<DashboardPayload, String> {
    let (settings, services) = sanitize_backup_payload(parse_backup(&json_text)?)?;
    let state = app.state::<AppState>();
    // Held across snapshot, apply and record so no other write can fall in between
    let _write_guard = state.write_lock.lock().await;
    let (previous_settings, previous_services) = {
        let guard = state.inner.lock().await;
        (guard.settings.clone(), guard.manual_services.clone())
    };
    apply_backup(&app, settings, services).await?;
    {
        let mut guard = state.inner.lock().await;
        guard.import_undo = Some(ImportUndo {
            settings: previous_settings,
            services: previous_services,
            imported_settings: guard.settings.clone(),
            imported_services: guard.manual_services.clone(),
        });
    }
    Ok(state.build_payload(&app).await)
}

/// Refuses an undo that would throw away edits made since the import.
fn check_import_undo(
    undo: &ImportUndo,
    settings: &AppSettings,
    services: &[ManualService],
) -> Result<(), String> {
    let vault_edited = undo.imported_services.len() != services.len()
        || undo
            .imported_services
            .iter()
            .zip(services)
            .any(|(a, b)| comparable_service(a) != comparable_service(b));
    if vault_edited {
        return Err(
            "The Vault changed after the import, so undoing would discard those edits.".to_string(),
        );
    }
    let as_value = |s: &AppSettings| serde_json::to_value(s).unwrap_or_default();
    if as_value(&undo.imported_settings) != as_value(settings) {
        return Err(
            "Settings changed after the import, so undoing would discard those changes."
                .to_string(),
        );
    }
    Ok(())
}

/// Puts back the settings and Vault from before the last import.
#[tauri::command]
async fn undo_backup_import(app: AppHandle) -> Result<DashboardPayload, String> {
    let state = app.state::<AppState>();
    let _write_guard = state.write_lock.lock().await;
    let undo = {
        let guard = state.inner.lock().await;
        let undo = guard
            .import_undo
            .as_ref()
            .ok_or_else(|| "There is no import to undo.".to_string())?;
        check_import_undo(undo, &guard.settings, &guard.manual_services)?;
        undo.clone()
    };
    let payload = apply_backup(&app, undo.settings, undo.services).await?;
    // Only a finished undo uses up the record; a refusal or failed save keeps it
    state.inner.lock().await.import_undo = None;
    Ok(payload)
}

/// Replaces settings and Vault together, rolling back if either can't be saved.
/// The caller holds `write_lock`.
async fn apply_backup(
    app: &AppHandle,
    mut cleaned_settings: AppSettings,
    mut cleaned_services: Vec<ManualService>,
) -> Result<DashboardPayload, String> {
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
    let (prev_settings, storage) = {
        let guard = state.inner.lock().await;
        (guard.settings.clone(), guard.storage.clone())
    };
    // Imports and undos never change API keys, so keep the current ones
    cleaned_settings.deepseek_api_key = prev_settings.deepseek_api_key.clone();
    cleaned_settings.openrouter_api_key = prev_settings.openrouter_api_key.clone();
    let prev_shortcut = prev_settings.global_shortcut.clone();
    let shortcut_changed = cleaned_settings.global_shortcut != prev_shortcut;

    if shortcut_changed
        && swap_global_shortcut(
            app,
            prev_shortcut.as_deref(),
            cleaned_settings.global_shortcut.as_deref(),
        )
        .is_err()
    {
        logging::log_warn(
            "backup",
            "imported global shortcut could not be registered; keeping previous shortcut",
        );
        // Keep persisted shortcut aligned with the restored OS hotkey
        cleaned_settings.global_shortcut = prev_shortcut.clone();
    }

    // Persist both files off-lock with rollback if the second write fails
    if let Err(err) = storage.save_settings_async(cleaned_settings.clone()).await {
        if shortcut_changed {
            let _ = register_global_shortcut(app, prev_shortcut.as_deref());
        }
        return Err(err);
    }
    if let Err(err) = storage
        .save_manual_services_async(cleaned_services.clone())
        .await
    {
        let _ = storage.save_settings_async(prev_settings).await;
        if shortcut_changed {
            let _ = register_global_shortcut(app, prev_shortcut.as_deref());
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
        diff,
        tray_handles,
        reminders_to_save,
        checkins_to_save,
        dropped_keys,
    ) = {
        let mut guard = state.inner.lock().await;
        let diff = diff_settings_change(&guard.settings, &cleaned_settings);

        let valid_raw_ids: std::collections::HashSet<String> =
            cleaned_services.iter().map(|s| s.id.clone()).collect();

        let dropped_keys: Vec<String> = guard
            .manual_services
            .iter()
            .filter(|s| s.has_api_key && !valid_raw_ids.contains(&s.id))
            .map(|s| s.id.clone())
            .collect();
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
            diff,
            guard.tray_handles.clone(),
            (guard.reset_reminders_sent.len() != rem_before)
                .then(|| guard.reset_reminders_sent.clone()),
            (guard.stale_checkins_sent.len() != chk_before)
                .then(|| guard.stale_checkins_sent.clone()),
            dropped_keys,
        )
    };

    if let Some(rem) = reminders_to_save {
        if let Err(err) = storage.save_reset_reminder_state_async(rem).await {
            logging::log_err("backup", "save reset reminder state", err);
        }
    }
    if let Some(chk) = checkins_to_save {
        if let Err(err) = storage.save_stale_checkins_async(chk).await {
            logging::log_err("backup", "save stale check-ins", err);
        }
    }
    if diff.theme_changed || diff.height_changed {
        if let Some(window) = app.get_webview_window("main") {
            if diff.theme_changed {
                apply_window_theme_effects(
                    &window,
                    &cleaned_settings.theme,
                    cleaned_settings.windows_acrylic,
                );
            }
            if diff.height_changed {
                apply_window_height_preset(&window, &cleaned_settings.window_height_preset);
                let resolved_rect = resolve_tray_rect(app, None);
                position_flyout_window(&window, resolved_rect);
            }
        }
    }

    if diff.paths_changed {
        // Match `commit_settings`: clear failure backoff so imported paths retry immediately (EXT-024)
        state.inner.lock().await.provider_failures.clear();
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
        app,
        &providers_snapshot,
        &manual_snapshot,
        &cleaned_settings,
        &tray_handles,
    );
    schedule_key_cleanup(app, dropped_keys);
    evaluate_manual_reminders_now(app).await;
    if diff.should_repoll {
        state.poll_trigger.notify_one();
    }

    state.persist_alert_levels().await;
    Ok(state.build_payload(app).await)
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

/// Merges restored history with any newer samples recorded after the clear (EXT-014).
fn merge_restored_history(
    mut restored: Vec<crate::models::HistorySample>,
    newer: Vec<crate::models::HistorySample>,
) -> Vec<crate::models::HistorySample> {
    restored.extend(newer);
    restored.sort_by_key(|s| s.ts_ms);
    restored.dedup_by(|a, b| a.ts_ms == b.ts_ms && a.bucket_id == b.bucket_id);
    restored
}

#[tauri::command]
async fn clear_usage_history(app: AppHandle) -> Result<DashboardPayload, String> {
    let state = app.state::<AppState>();
    let _write_guard = state.write_lock.lock().await;
    // Hold `commit_lock` too so a running poll cannot append between disk clear and memory clear (EXT-014)
    let _commit_guard = state.commit_lock.lock().await;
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
    let _commit_guard = state.commit_lock.lock().await;
    let (storage, restore_seq, to_restore, newer_samples) = {
        let mut guard = state.inner.lock().await;
        let seq = guard.storage.next_history_seq();
        (
            guard.storage.clone(),
            seq,
            guard.last_cleared_history.take(),
            guard.history.clone(),
        )
    };
    if let Some(hist) = to_restore {
        let merged = merge_restored_history(hist, newer_samples);
        storage
            .save_history_async(restore_seq, merged.clone())
            .await?;
        let mut guard = state.inner.lock().await;
        guard.cached_burn_rates = compute_burn_rates(&merged);
        guard.history = merged;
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
async fn set_mini_mode(app: AppHandle, enabled: bool, height_px: Option<f64>) {
    let preset_h = if enabled {
        height_px.unwrap_or(196.0).clamp(172.0, 310.0)
    } else {
        let state = app.state::<AppState>();
        let guard = state.inner.lock().await;
        height_for_preset(&guard.settings.window_height_preset)
    };
    if let Some(window) = app.get_webview_window("main") {
        set_flyout_height(&window, preset_h);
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

/// Shared graceful exit path used by both the `quit_app` command and tray Quit item (EXT-024).
async fn perform_graceful_quit(app: AppHandle) {
    cleanup_sound();
    flush_jsonl_cache();
    shutdown_codex_client().await;
    app.exit(0);
}

#[tauri::command]
async fn quit_app(app: AppHandle) {
    perform_graceful_quit(app).await;
}

/// Shared tray menu boolean-toggle writer (EXT-024, EXT-008).
fn spawn_tray_setting_toggle<F>(app: &AppHandle, label: &'static str, toggle_and_should_wake: F)
where
    F: FnOnce(&mut AppSettings) -> bool + Send + 'static,
{
    let handle = app.clone();
    tauri::async_runtime::spawn(async move {
        let state = handle.state::<AppState>();
        let _write_guard = state.write_lock.lock().await;
        let (storage, next_settings, wake_poll) = {
            let guard = state.inner.lock().await;
            let mut next = guard.settings.clone();
            let wake = toggle_and_should_wake(&mut next);
            (guard.storage.clone(), next, wake)
        };
        if let Err(err) = storage.save_settings_async(next_settings.clone()).await {
            logging::log_err("tray", label, err);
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
        if wake_poll {
            state.poll_trigger.notify_one();
        }
        let payload = state.build_payload(&handle).await;
        let _ = handle.emit(EVENT_STATE_UPDATED, &payload);
    });
}

/// WebKitGTK draws nothing at all, leaving an invisible window, when NVIDIA's
/// driver refuses its shared GPU buffers. Its other renderer works there.
#[cfg(target_os = "linux")]
fn needs_webkit_dmabuf_workaround(nvidia_driver_loaded: bool, user_choice_set: bool) -> bool {
    nvidia_driver_loaded && !user_choice_set
}

pub fn run() {
    // Must happen before any thread or web view starts
    #[cfg(target_os = "linux")]
    {
        const DMABUF_VAR: &str = "WEBKIT_DISABLE_DMABUF_RENDERER";
        if needs_webkit_dmabuf_workaround(
            std::path::Path::new("/proc/driver/nvidia/version").exists(),
            std::env::var_os(DMABUF_VAR).is_some(),
        ) {
            std::env::set_var(DMABUF_VAR, "1");
        }
    }

    // Cap Tokio worker pool to 2 threads (instead of 1 per logical core) to reduce
    // background thread stacks & context switching for a lightweight tray utility.
    let rt = tokio::runtime::Builder::new_multi_thread()
        .worker_threads(2)
        .max_blocking_threads(8)
        .thread_name("arsenal-rt")
        .enable_all()
        .build()
        .expect("failed to build Tokio runtime");
    tauri::async_runtime::set(rt.handle().clone());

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
            logging::init_log_dir(app_data_dir.clone());
            logging::log_info("startup", concat!("AI Arsenal v", env!("CARGO_PKG_VERSION"), " starting"));
            let storage = AppStorage::new(app_data_dir);
            let app_state = AppState::new(storage);
            let (
                initial_shortcut,
                initial_theme,
                initial_acrylic,
                initial_notifications_on,
                initial_sound_on,
                initial_reset_reminders_on,
                initial_snoozed,
                initial_height_preset,
                initial_warn_pct,
                initial_crit_pct,
            ) = {
                let inner = app_state.inner.blocking_lock();
                (
                    inner.settings.global_shortcut.clone(),
                    inner.settings.theme.clone(),
                    inner.settings.windows_acrylic,
                    inner.settings.notifications_enabled,
                    inner.settings.notification_sound_enabled,
                    inner.settings.reset_reminders_enabled,
                    is_snoozed(&inner.settings, Utc::now()),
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
                "Reset Reminders",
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

            // On Linux a click always opens this menu, so the way in goes first
            #[cfg(target_os = "linux")]
            let head: [&dyn IsMenuItem<tauri::Wry>; 4] =
                [&open_item, &sep0, &summary_item, &reset_watch_item];
            #[cfg(not(target_os = "linux"))]
            let head: [&dyn IsMenuItem<tauri::Wry>; 4] =
                [&summary_item, &reset_watch_item, &sep0, &open_item];
            let menu = Menu::with_items(
                app,
                &[
                    head[0],
                    head[1],
                    head[2],
                    head[3],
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
                .tooltip("AI Arsenal — Live AI Quota Monitor")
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
                        spawn_tray_setting_toggle(app, "toggle notifications", |s| {
                            s.notifications_enabled = !s.notifications_enabled;
                            s.notifications_enabled
                        });
                    }
                    MENU_SOUND => {
                        spawn_tray_setting_toggle(app, "toggle notification sound", |s| {
                            s.notification_sound_enabled = !s.notification_sound_enabled;
                            false
                        });
                    }
                    MENU_RESET_REMINDERS => {
                        spawn_tray_setting_toggle(app, "toggle reset reminders", |s| {
                            s.reset_reminders_enabled = !s.reset_reminders_enabled;
                            s.notifications_enabled && s.reset_reminders_enabled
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
                        if let Err(err) = res {
                            logging::log_err("tray", "toggle autostart", err);
                        } else {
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
                        tauri::async_runtime::spawn(perform_graceful_quit(handle));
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
                        toggle_flyout_unless_just_hidden(tray.app_handle(), Some(rect));
                    }
                })
                .build(app)?;

            if let Some(window) = app.get_webview_window("main") {
                apply_window_theme_effects(&window, &initial_theme, initial_acrylic);
                apply_window_height_preset(&window, &initial_height_preset);

                #[cfg(any(target_os = "macos", target_os = "linux"))]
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
                            let state = app_clone.state::<AppState>();
                            if state.dialog_open.load(Ordering::Acquire) {
                                return;
                            }
                            let should_hide = {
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
            if let Err(err) = register_global_shortcut(app.handle(), initial_shortcut.as_deref()) {
                logging::log_err("startup", "register global shortcut", err);
            }

            let launched_minimized = std::env::args().any(|a| a == "--minimized");
            if !launched_minimized {
                show_flyout(app.handle(), None);
            } else {
                // Suspend WebView2 & trim working set shortly after hidden `--minimized` startup
                schedule_idle_suspend(app.handle(), 3);
            }

            // Hydrate OS keychain probes, CLI diagnostics, and managed bridge off the main thread (EXT-041)
            let probe_handle = app.handle().clone();
            tauri::async_runtime::spawn(AppState::hydrate_startup_probes(probe_handle));

            spawn_background_poller(app.handle().clone());

            let cleanup_handle = app.handle().clone();
            tauri::async_runtime::spawn(async move {
                purge_deleted_service_keys(&cleanup_handle, true).await;
            });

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
            patch_settings,
            snooze_alerts,
            set_autostart,
            upsert_manual_service,
            update_manual_service_value,
            renew_manual_service,
            dismiss_notices,
            get_bucket_history,
            reorder_manual_services,
            delete_manual_service,
            restore_manual_service,
            set_live_api_key,
            set_manual_api_key,
            sync_manual_service_now,
            export_backup_json,
            export_backup_to_downloads,
            preview_backup_json,
            import_backup_json,
            undo_backup_import,
            set_claude_bridge,
            clear_usage_history,
            restore_usage_history,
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
            flush_jsonl_cache();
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
    fn flyout_is_placed_by_its_real_size_even_before_it_was_shown() {
        assert_eq!(flyout_size_or_requested(Some((34.0, 56.0)), 660.0), (440.0, 660.0));
        assert_eq!(flyout_size_or_requested(None, 196.0), (440.0, 196.0));
        assert_eq!(flyout_size_or_requested(Some((440.0, 800.0)), 660.0), (440.0, 800.0));
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn webkit_workaround_is_nvidia_only_and_respects_the_user() {
        assert!(needs_webkit_dmabuf_workaround(true, false));
        assert!(!needs_webkit_dmabuf_workaround(true, true));
        assert!(!needs_webkit_dmabuf_workaround(false, false));
    }

    #[test]
    fn backup_preview_lists_every_kind_of_change() {
        let svc = |id: &str, value: f64| -> ManualService {
            serde_json::from_value(serde_json::json!({
                "id": id, "name": id, "subtitle": "", "iconKey": "x", "accentColor": "#fff",
                "unit": "usd", "displayMode": "remaining", "currentValue": value, "maxValue": 50,
                "resetLabel": null, "notes": "", "updatedAt": ""
            }))
            .unwrap()
        };
        let current = AppSettings::default();
        let next = AppSettings {
            theme: "cyber".to_string(),
            ..current.clone()
        };
        let mut same = svc("same", 1.0);
        same.updated_at = "later".to_string();
        let preview = diff_backup(
            &current,
            &[svc("same", 1.0), svc("edited", 1.0), svc("gone", 1.0)],
            &next,
            &[same, svc("edited", 2.0), svc("new", 1.0)],
            "2026-12-01T00:00:00Z".to_string(),
        );
        assert_eq!(preview.added, ["new"]);
        assert_eq!(preview.removed, ["gone"]);
        assert_eq!(preview.changed, ["edited"]);
        assert_eq!(preview.unchanged_count, 1);
        assert_eq!(preview.changed_settings, ["theme"]);
    }

    #[test]
    fn backup_import_never_carries_api_keys() {
        let backup = BackupPayload {
            version: 1,
            exported_at: Utc::now().to_rfc3339(),
            settings: AppSettings {
                deepseek_api_key: Some("sk-from-a-file".to_string()),
                openrouter_api_key: Some("sk-or-from-a-file".to_string()),
                ..AppSettings::default()
            },
            manual_services: Vec::new(),
        };
        let (settings, _) = sanitize_backup_payload(backup).unwrap();
        assert_eq!(settings.deepseek_api_key, None);
        assert_eq!(settings.openrouter_api_key, None);
    }

    #[test]
    fn import_undo_refuses_to_discard_later_vault_or_settings_edits() {
        let card: ManualService = serde_json::from_value(serde_json::json!({
            "id": "a", "name": "a", "subtitle": "", "iconKey": "x", "accentColor": "#fff",
            "unit": "usd", "displayMode": "remaining", "currentValue": 1, "maxValue": 50,
            "resetLabel": null, "notes": "", "updatedAt": ""
        }))
        .unwrap();
        let imported = AppSettings {
            theme: "cyber".to_string(),
            ..AppSettings::default()
        };
        let undo = ImportUndo {
            settings: AppSettings::default(),
            services: Vec::new(),
            imported_settings: imported.clone(),
            imported_services: vec![card.clone()],
        };
        assert!(check_import_undo(&undo, &imported, std::slice::from_ref(&card)).is_ok());

        let edited_card = ManualService {
            current_value: 9.0,
            ..card.clone()
        };
        let err = check_import_undo(&undo, &imported, &[edited_card]).unwrap_err();
        assert!(err.contains("Vault changed"), "{err}");

        let snoozed = AppSettings {
            snooze_until: Some("2030-01-01T00:00:00Z".to_string()),
            ..imported
        };
        let err = check_import_undo(&undo, &snoozed, &[card]).unwrap_err();
        assert!(err.contains("Settings changed"), "{err}");
    }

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
            reset_cadence: None,
            next_reset_at: None,
            auto_reset_enabled: false,
            api_provider: None,
            has_api_key: false,
            last_sync_error: None,
            last_synced_at: None,
            currency: None,
            reset_anchor_day: None,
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

    fn patch(json: serde_json::Value) -> serde_json::Map<String, serde_json::Value> {
        json.as_object().cloned().expect("patch must be an object")
    }

    #[test]
    fn settings_patch_changes_only_given_fields() {
        let current = AppSettings {
            notifications_enabled: false,
            snooze_until: Some("2030-01-01T00:00:00Z".to_string()),
            ..AppSettings::default()
        };
        let next =
            merge_settings_patch(&current, patch(serde_json::json!({ "theme": "midnight" })))
                .unwrap();
        assert_eq!(next.theme, "midnight");
        // A tray toggle or snooze committed earlier is not reverted by an unrelated UI edit.
        assert!(!next.notifications_enabled);
        assert_eq!(next.snooze_until, current.snooze_until);
        assert_eq!(next.poll_interval_secs, current.poll_interval_secs);
    }

    #[test]
    fn interleaved_settings_patches_both_persist() {
        let base = AppSettings::default();
        // Two edits built from the same snapshot, committed one after the other.
        let after_first =
            merge_settings_patch(&base, patch(serde_json::json!({ "theme": "glass" }))).unwrap();
        let after_second = merge_settings_patch(
            &after_first,
            patch(serde_json::json!({ "pinWindow": true })),
        )
        .unwrap();
        assert_eq!(after_second.theme, "glass");
        assert!(after_second.pin_window);
    }

    #[test]
    fn settings_patch_null_clears_optional_fields() {
        let current = AppSettings {
            global_shortcut: Some("Ctrl+Shift+A".to_string()),
            agy_path_override: Some("/opt/agy".to_string()),
            ..AppSettings::default()
        };
        let next = merge_settings_patch(
            &current,
            patch(serde_json::json!({ "globalShortcut": null, "agyPathOverride": null })),
        )
        .unwrap();
        assert_eq!(next.global_shortcut, None);
        assert_eq!(next.agy_path_override, None);
    }

    #[test]
    fn settings_patch_rejects_unknown_keys_bad_types_and_api_keys() {
        let current = AppSettings::default();
        let unknown = merge_settings_patch(&current, patch(serde_json::json!({ "thme": "glass" })));
        assert!(unknown.unwrap_err().contains("Unknown setting: thme"));
        let bad_type =
            merge_settings_patch(&current, patch(serde_json::json!({ "pinWindow": "yes" })));
        assert!(bad_type.unwrap_err().starts_with("Invalid settings patch"));
        let key = merge_settings_patch(
            &current,
            patch(serde_json::json!({ "deepseekApiKey": "sk-test" })),
        );
        assert!(key.unwrap_err().contains("OS vault"));
    }

    #[test]
    fn empty_settings_patch_is_a_no_op() {
        let current = AppSettings {
            theme: "light".to_string(),
            ..AppSettings::default()
        };
        let next = merge_settings_patch(&current, serde_json::Map::new()).unwrap();
        assert_eq!(
            serde_json::to_value(&next).unwrap(),
            serde_json::to_value(&current).unwrap()
        );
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

    #[tokio::test]
    async fn concurrent_patch_settings_under_app_state_preserves_both_updates() {
        let dir = std::env::temp_dir().join(format!("ai-arsenal-patch-{}", Uuid::new_v4()));
        let state = std::sync::Arc::new(AppState::new(AppStorage::new(dir.clone())));

        let s1 = state.clone();
        let t1 = tokio::spawn(async move {
            let _guard = s1.write_lock.lock().await;
            let (cur, storage) = {
                let g = s1.inner.lock().await;
                (g.settings.clone(), g.storage.clone())
            };
            let next = clean_settings(
                merge_settings_patch(&cur, patch(serde_json::json!({ "theme": "cyber" }))).unwrap(),
            );
            storage.save_settings_async(next.clone()).await.unwrap();
            s1.inner.lock().await.settings = next;
        });

        let s2 = state.clone();
        let t2 = tokio::spawn(async move {
            let _guard = s2.write_lock.lock().await;
            let (cur, storage) = {
                let g = s2.inner.lock().await;
                (g.settings.clone(), g.storage.clone())
            };
            let next = clean_settings(
                merge_settings_patch(&cur, patch(serde_json::json!({ "pinWindow": true }))).unwrap(),
            );
            storage.save_settings_async(next.clone()).await.unwrap();
            s2.inner.lock().await.settings = next;
        });

        t1.await.unwrap();
        t2.await.unwrap();

        let final_settings = state.inner.lock().await.settings.clone();
        assert_eq!(final_settings.theme, "cyber");
        assert!(final_settings.pin_window);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn clean_settings_allows_hiding_api_balance_providers_and_caps_snooze() {
        let far_future = (Utc::now() + chrono::Duration::hours(200)).to_rfc3339();
        let dirty = AppSettings {
            hidden_providers: vec!["deepseek-api".to_string(), "openrouter-api".to_string()],
            snooze_until: Some(far_future),
            tray_metric: "bad metric!!".to_string(),
            ..AppSettings::default()
        };
        let cleaned = clean_settings(dirty);
        assert!(cleaned.hidden_providers.contains(&"deepseek-api".to_string()));
        assert!(cleaned.hidden_providers.contains(&"openrouter-api".to_string()));
        assert_eq!(cleaned.tray_metric, "lowest_all");
        let snooze_dt = chrono::DateTime::parse_from_rfc3339(cleaned.snooze_until.as_deref().unwrap())
            .unwrap()
            .with_timezone(&Utc);
        assert!((snooze_dt - Utc::now()).num_hours() <= 24);
    }

    #[test]
    fn merge_restored_history_preserves_samples_recorded_after_clear() {
        let mk = |ts_ms: i64, id: &str| crate::models::HistorySample {
            timestamp: String::new(),
            ts_ms,
            bucket_id: id.to_string(),
            remaining_fraction: 0.5,
        };
        let restored = vec![mk(100, "a"), mk(200, "a")];
        let newer = vec![mk(200, "a"), mk(300, "a")];
        let merged = merge_restored_history(restored, newer);
        let times: Vec<i64> = merged.iter().map(|s| s.ts_ms).collect();
        assert_eq!(times, [100, 200, 300]);
    }

    #[test]
    fn sanitize_manual_service_unifies_reset_dates_and_bounds_anchor_day() {
        let svc: ManualService = serde_json::from_value(serde_json::json!({
            "id": "x", "name": "  Flow  ", "subtitle": "", "iconKey": "x", "accentColor": "#fff",
            "unit": "usd", "displayMode": "remaining", "currentValue": 5, "maxValue": 50,
            "resetLabel": null, "nextResetAt": "2027-05-01T00:00:00Z", "resetAnchorDay": 99,
            "hasApiKey": true, "notes": "", "updatedAt": ""
        }))
        .unwrap();
        let cleaned = sanitize_manual_service(svc, "2027-01-02T00:00:00Z").unwrap();
        assert_eq!(cleaned.name, "Flow");
        assert!(!cleaned.has_api_key, "client hasApiKey must never be trusted");
        assert_eq!(cleaned.reset_at, cleaned.next_reset_at);
        assert!(cleaned.reset_at.is_some());
        assert!(cleaned.reset_anchor_day.is_some_and(|d| (1..=31).contains(&d)));
    }
}
