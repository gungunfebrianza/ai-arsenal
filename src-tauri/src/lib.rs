mod models;
mod monitor;
mod providers;
mod storage;
mod tray_icon;

use chrono::Utc;
use tauri::menu::{CheckMenuItem, Menu, MenuItem, PredefinedMenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{AppHandle, Emitter, Manager, PhysicalPosition, Rect, WebviewWindow, WindowEvent};
use tauri_plugin_autostart::{MacosLauncher, ManagerExt};
use tauri_plugin_notification::NotificationExt;
use uuid::Uuid;

use crate::models::{AppSettings, DashboardPayload, ManualService, ManualServiceInput};
use crate::monitor::{
    poll_once, spawn_background_poller, update_tray_appearance, AppState, EVENT_STATE_UPDATED,
    TRAY_ID,
};
use crate::providers::claude::{install_bridge_plugin, remove_bridge_plugin};
use crate::storage::AppStorage;
use crate::tray_icon::render_quota_tray_icon;

const MENU_OPEN: &str = "open";
const MENU_REFRESH: &str = "refresh";
const MENU_AUTOSTART: &str = "autostart";
const MENU_QUIT: &str = "quit";

/// Positions the flyout neatly above the clicked tray icon (or bottom-right of the
/// active monitor work area) while properly preserving negative multi-monitor coordinates.
fn position_flyout_window(window: &WebviewWindow, tray_rect: Option<Rect>) {
    let Ok(win_size) = window.outer_size() else {
        return;
    };

    let anchor_point: Option<(i32, i32)> = tray_rect.and_then(|r| {
        let pos = match r.position {
            tauri::Position::Physical(p) => (p.x, p.y),
            tauri::Position::Logical(p) => (p.x.round() as i32, p.y.round() as i32),
        };
        let sz = match r.size {
            tauri::Size::Physical(s) => (s.width as i32, s.height as i32),
            tauri::Size::Logical(s) => (s.width.round() as i32, s.height.round() as i32),
        };
        Some((pos.0 + sz.0 / 2, pos.1))
    });

    // Pick monitor containing the tray click point if available, else current/primary monitor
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
        let margin = (10.0 * scale).round() as i32;

        let min_x = work_area.position.x + margin;
        let max_x = work_area.position.x + work_area.size.width as i32 - win_size.width as i32 - margin;
        let min_y = work_area.position.y + margin;
        let max_y = work_area.position.y + work_area.size.height as i32 - win_size.height as i32 - margin;

        let desired_x = anchor_point
            .map(|(ax, _)| ax - (win_size.width as i32) / 2)
            .unwrap_or(max_x);

        let x = desired_x.clamp(min_x.min(max_x), max_x.max(min_x));
        let y = max_y.max(min_y);

        let _ = window.set_position(PhysicalPosition::new(x, y));
    }
}

fn show_flyout(app: &AppHandle, tray_rect: Option<Rect>) {
    if let Some(window) = app.get_webview_window("main") {
        position_flyout_window(&window, tray_rect);
        let _ = window.show();
        let _ = window.unminimize();
        let _ = window.set_focus();
    }
}

fn toggle_flyout(app: &AppHandle, tray_rect: Option<Rect>) {
    if let Some(window) = app.get_webview_window("main") {
        let is_visible = window.is_visible().unwrap_or(false);
        if is_visible {
            let _ = window.hide();
        } else {
            show_flyout(app, tray_rect);
        }
    }
}

#[tauri::command]
async fn get_dashboard_state(app: AppHandle) -> Result<DashboardPayload, String> {
    let state = app.state::<AppState>();
    Ok(state.build_payload(&app).await)
}

#[tauri::command]
async fn refresh_now(app: AppHandle) -> Result<DashboardPayload, String> {
    Ok(poll_once(&app).await)
}

#[tauri::command]
async fn update_settings(
    app: AppHandle,
    settings: AppSettings,
) -> Result<DashboardPayload, String> {
    let state = app.state::<AppState>();
    let (providers_snapshot, cleaned_settings, should_repoll) = {
        let mut guard = state.inner.lock().await;
        let mut cleaned = settings;
        cleaned.poll_interval_secs = cleaned.poll_interval_secs.clamp(15, 3600);
        cleaned.warn_threshold_pct = cleaned.warn_threshold_pct.clamp(1, 95);
        cleaned.critical_threshold_pct = cleaned
            .critical_threshold_pct
            .clamp(1, cleaned.warn_threshold_pct);

        let needs_poll = cleaned.poll_interval_secs != guard.settings.poll_interval_secs
            || cleaned.agy_path_override != guard.settings.agy_path_override
            || cleaned.codex_path_override != guard.settings.codex_path_override;

        guard.storage.save_settings(&cleaned)?;
        guard.settings = cleaned.clone();
        (guard.providers.clone(), cleaned, needs_poll)
    };

    update_tray_appearance(&app, &providers_snapshot, &cleaned_settings);
    if should_repoll {
        state.poll_trigger.notify_one();
    }

    let payload = state.build_payload(&app).await;
    let _ = app.emit(EVENT_STATE_UPDATED, &payload);
    Ok(payload)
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
        let guard = state.inner.lock().await;
        if let Some(ref item) = guard.autostart_menu_item {
            let _ = item.set_checked(enabled);
        }
    }

    let payload = state.build_payload(&app).await;
    let _ = app.emit(EVENT_STATE_UPDATED, &payload);
    Ok(payload)
}

#[tauri::command]
async fn upsert_manual_service(
    app: AppHandle,
    input: ManualServiceInput,
) -> Result<DashboardPayload, String> {
    let state = app.state::<AppState>();
    let now = Utc::now().to_rfc3339();
    {
        let mut guard = state.inner.lock().await;
        let max_val = input.max_value.max(1.0);
        let cur_val = input.current_value.clamp(0.0, max_val);

        if let Some(ref existing_id) = input.id {
            if let Some(existing) = guard
                .manual_services
                .iter_mut()
                .find(|s| s.id == *existing_id)
            {
                existing.name = input.name.trim().to_string();
                existing.subtitle = input.subtitle.trim().to_string();
                existing.icon_key = input.icon_key;
                existing.accent_color = input.accent_color;
                existing.unit = input.unit;
                existing.display_mode = input.display_mode;
                existing.current_value = cur_val;
                existing.max_value = max_val;
                existing.reset_label = input.reset_label;
                existing.notes = input.notes;
                existing.updated_at = now;
            }
        } else {
            guard.manual_services.push(ManualService {
                id: Uuid::new_v4().to_string(),
                name: input.name.trim().to_string(),
                subtitle: input.subtitle.trim().to_string(),
                icon_key: input.icon_key,
                accent_color: input.accent_color,
                unit: input.unit,
                display_mode: input.display_mode,
                current_value: cur_val,
                max_value: max_val,
                reset_label: input.reset_label,
                notes: input.notes,
                updated_at: now,
            });
        }

        let services_clone = guard.manual_services.clone();
        guard.storage.save_manual_services(&services_clone)?;
    }

    let payload = state.build_payload(&app).await;
    let _ = app.emit(EVENT_STATE_UPDATED, &payload);
    Ok(payload)
}

#[tauri::command]
async fn update_manual_service_value(
    app: AppHandle,
    id: String,
    current_value: f64,
) -> Result<DashboardPayload, String> {
    let state = app.state::<AppState>();
    let now = Utc::now().to_rfc3339();
    {
        let mut guard = state.inner.lock().await;
        if let Some(svc) = guard.manual_services.iter_mut().find(|s| s.id == id) {
            svc.current_value = current_value.clamp(0.0, svc.max_value.max(1.0));
            svc.updated_at = now;
        }
        let services_clone = guard.manual_services.clone();
        guard.storage.save_manual_services(&services_clone)?;
    }

    let payload = state.build_payload(&app).await;
    let _ = app.emit(EVENT_STATE_UPDATED, &payload);
    Ok(payload)
}

#[tauri::command]
async fn reorder_manual_services(
    app: AppHandle,
    ordered_ids: Vec<String>,
) -> Result<DashboardPayload, String> {
    let state = app.state::<AppState>();
    {
        let mut guard = state.inner.lock().await;
        let mut reordered = Vec::with_capacity(guard.manual_services.len());
        for id in &ordered_ids {
            if let Some(pos) = guard.manual_services.iter().position(|s| s.id == *id) {
                reordered.push(guard.manual_services.remove(pos));
            }
        }
        reordered.append(&mut guard.manual_services);
        guard.manual_services = reordered;

        let services_clone = guard.manual_services.clone();
        guard.storage.save_manual_services(&services_clone)?;
    }

    let payload = state.build_payload(&app).await;
    let _ = app.emit(EVENT_STATE_UPDATED, &payload);
    Ok(payload)
}

#[tauri::command]
async fn delete_manual_service(app: AppHandle, id: String) -> Result<DashboardPayload, String> {
    let state = app.state::<AppState>();
    {
        let mut guard = state.inner.lock().await;
        guard.manual_services.retain(|s| s.id != id);
        let services_clone = guard.manual_services.clone();
        guard.storage.save_manual_services(&services_clone)?;
    }

    let payload = state.build_payload(&app).await;
    let _ = app.emit(EVENT_STATE_UPDATED, &payload);
    Ok(payload)
}

#[tauri::command]
async fn set_claude_bridge(app: AppHandle, enabled: bool) -> Result<DashboardPayload, String> {
    if enabled {
        install_bridge_plugin()?;
    } else {
        remove_bridge_plugin()?;
    }
    Ok(poll_once(&app).await)
}

#[tauri::command]
async fn clear_usage_history(app: AppHandle) -> Result<DashboardPayload, String> {
    let state = app.state::<AppState>();
    {
        let mut guard = state.inner.lock().await;
        guard.history.clear();
        guard.storage.clear_history()?;
    }

    let payload = state.build_payload(&app).await;
    let _ = app.emit(EVENT_STATE_UPDATED, &payload);
    Ok(payload)
}

#[tauri::command]
async fn send_test_notification(app: AppHandle) -> Result<(), String> {
    app.notification()
        .builder()
        .title("AI Arsenal Alert Test")
        .body("Low-quota notifications are active and ready.")
        .show()
        .map_err(|e| e.to_string())
}

#[tauri::command]
fn hide_window(app: AppHandle) {
    if let Some(win) = app.get_webview_window("main") {
        let _ = win.hide();
    }
}

#[tauri::command]
fn quit_app(app: AppHandle) {
    app.exit(0);
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_single_instance::init(|app, _args, _cwd| {
            show_flyout(app, None);
        }))
        .plugin(tauri_plugin_notification::init())
        .plugin(tauri_plugin_autostart::init(
            MacosLauncher::LaunchAgent,
            Some(vec!["--minimized"]),
        ))
        .setup(|app| {
            let app_data_dir = app
                .path()
                .app_data_dir()
                .expect("failed to resolve app data dir");
            let storage = AppStorage::new(app_data_dir);
            let app_state = AppState::new(storage);

            let autostart_checked = app.autolaunch().is_enabled().unwrap_or(false);

            let open_item =
                MenuItem::with_id(app, MENU_OPEN, "Open AI Arsenal", true, None::<&str>)?;
            let refresh_item =
                MenuItem::with_id(app, MENU_REFRESH, "Refresh Now", true, None::<&str>)?;
            let sep1 = PredefinedMenuItem::separator(app)?;
            let autostart_item = CheckMenuItem::with_id(
                app,
                MENU_AUTOSTART,
                "Start with Windows",
                true,
                autostart_checked,
                None::<&str>,
            )?;
            let sep2 = PredefinedMenuItem::separator(app)?;
            let quit_item =
                MenuItem::with_id(app, MENU_QUIT, "Quit AI Arsenal", true, None::<&str>)?;

            {
                let mut inner = app_state.inner.blocking_lock();
                inner.autostart_menu_item = Some(autostart_item.clone());
            }
            app.manage(app_state);

            let menu = Menu::with_items(
                app,
                &[
                    &open_item,
                    &refresh_item,
                    &sep1,
                    &autostart_item,
                    &sep2,
                    &quit_item,
                ],
            )?;

            let autostart_item_handle = autostart_item.clone();

            TrayIconBuilder::with_id(TRAY_ID)
                .icon(render_quota_tray_icon(None, false))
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
                                let payload = state.build_payload(&handle).await;
                                let _ = handle.emit(EVENT_STATE_UPDATED, &payload);
                            });
                        }
                    }
                    MENU_QUIT => app.exit(0),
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
                        toggle_flyout(tray.app_handle(), Some(rect));
                    }
                })
                .build(app)?;

            // Auto-hide flyout on focus loss unless user pinned it
            if let Some(window) = app.get_webview_window("main") {
                let win_handle = window.clone();
                let app_handle = app.handle().clone();
                window.on_window_event(move |event| {
                    if let WindowEvent::Focused(false) = event {
                        let app_clone = app_handle.clone();
                        let win_clone = win_handle.clone();
                        tauri::async_runtime::spawn(async move {
                            let pinned = {
                                let state = app_clone.state::<AppState>();
                                let guard = state.inner.lock().await;
                                guard.settings.pin_window
                            };
                            if !pinned {
                                let _ = win_clone.hide();
                            }
                        });
                    }
                });
            }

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
            set_claude_bridge,
            clear_usage_history,
            send_test_notification,
            hide_window,
            quit_app
        ])
        .run(tauri::generate_context!())
        .expect("error while running AI Arsenal");
}
