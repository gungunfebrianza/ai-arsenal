use std::collections::HashMap;
use std::fs;
use std::sync::Arc;
use std::time::{Duration, SystemTime};

use chrono::Utc;
use tauri::menu::CheckMenuItem;
use tauri::{AppHandle, Emitter, Manager, Wry};
use tauri_plugin_autostart::ManagerExt;
use tauri_plugin_notification::NotificationExt;
use tokio::sync::{Mutex, Notify};

use crate::models::{
    AppSettings, DashboardPayload, HistorySample, ManualService, ProviderSnapshot, QuotaBucket,
};
use crate::providers::build_live_providers;
use crate::providers::claude::{is_bridge_installed, telemetry_file_path};
use crate::storage::{compute_burn_rates, AppStorage};
use crate::tray_icon::render_quota_tray_icon;

pub const TRAY_ID: &str = "ai-arsenal-tray";
pub const EVENT_STATE_UPDATED: &str = "arsenal://state-updated";

pub struct SharedInner {
    pub storage: AppStorage,
    pub providers: Vec<ProviderSnapshot>,
    pub manual_services: Vec<ManualService>,
    pub history: Vec<HistorySample>,
    pub settings: AppSettings,
    pub last_poll_at: Option<String>,
    /// Tracks alert state per bucket_id: 0 = ok, 1 = warn sent, 2 = critical sent
    pub alert_levels_sent: HashMap<String, u8>,
    pub autostart_menu_item: Option<CheckMenuItem<Wry>>,
}

pub struct AppState {
    pub inner: Mutex<SharedInner>,
    pub poll_trigger: Arc<Notify>,
    /// Single-flight lock prevents overlapping `poll_once` executions & duplicate history rows
    pub poll_lock: Mutex<()>,
}

impl AppState {
    pub fn new(storage: AppStorage) -> Self {
        let settings = storage.load_settings();
        let manual_services = storage.load_manual_services();
        let history = storage.load_history();
        Self {
            inner: Mutex::new(SharedInner {
                storage,
                providers: Vec::new(),
                manual_services,
                history,
                settings,
                last_poll_at: None,
                alert_levels_sent: HashMap::new(),
                autostart_menu_item: None,
            }),
            poll_trigger: Arc::new(Notify::new()),
            poll_lock: Mutex::new(()),
        }
    }

    pub async fn build_payload(&self, app: &AppHandle) -> DashboardPayload {
        let autostart_enabled = app.autolaunch().is_enabled().unwrap_or(false);
        let guard = self.inner.lock().await;
        DashboardPayload {
            providers: guard.providers.clone(),
            manual_services: guard.manual_services.clone(),
            burn_rates: compute_burn_rates(&guard.history),
            settings: guard.settings.clone(),
            autostart_enabled,
            claude_bridge_installed: is_bridge_installed(),
            last_poll_at: guard.last_poll_at.clone(),
        }
    }
}

fn lowest_bucket_in(providers: &[ProviderSnapshot], provider_filter: Option<&str>) -> Option<f64> {
    let min = providers
        .iter()
        .filter(|p| p.status == "ok")
        .filter(|p| provider_filter.map(|f| p.id == f).unwrap_or(true))
        .flat_map(|p| p.groups.iter())
        .flat_map(|g| g.buckets.iter())
        .filter(|b| !b.expired)
        .map(|b| b.remaining_fraction)
        .fold(f64::INFINITY, f64::min);

    if min.is_finite() {
        Some(min)
    } else {
        None
    }
}

fn find_tray_metric(providers: &[ProviderSnapshot], metric: &str) -> (Option<f64>, bool, String) {
    if providers.is_empty() {
        return (None, false, "AI Arsenal — Loading live quotas...".to_string());
    }

    let any_ok = providers.iter().any(|p| p.status == "ok");
    if !any_ok {
        return (
            None,
            true,
            "AI Arsenal — Unable to reach live AI providers".to_string(),
        );
    }

    let all_buckets: Vec<&QuotaBucket> = providers
        .iter()
        .filter(|p| p.status == "ok")
        .flat_map(|p| p.groups.iter())
        .flat_map(|g| g.buckets.iter())
        .collect();

    let selected_fraction = match metric {
        "lowest_all" => lowest_bucket_in(providers, None),
        "lowest_antigravity" => lowest_bucket_in(providers, Some("antigravity")),
        "lowest_codex" => lowest_bucket_in(providers, Some("codex")),
        "lowest_claude" => lowest_bucket_in(providers, Some("claude")),
        specific_id => all_buckets
            .iter()
            .find(|b| b.id == specific_id)
            .map(|b| b.remaining_fraction)
            .or_else(|| lowest_bucket_in(providers, None)),
    };

    let mut summary_parts = Vec::new();
    for provider in providers {
        if provider.status != "ok" {
            continue;
        }
        let short_name = match provider.id.as_str() {
            "antigravity" => "AGY",
            "codex" => "Codex",
            "claude" => "Claude",
            other => other,
        };

        let min_p = provider
            .groups
            .iter()
            .flat_map(|g| g.buckets.iter())
            .filter(|b| !b.expired)
            .map(|b| b.remaining_fraction)
            .fold(f64::INFINITY, f64::min);

        if min_p.is_finite() {
            summary_parts.push(format!(
                "{}: {}%",
                short_name,
                (min_p * 100.0).round() as i32
            ));
        } else if let Some(first_metric) = provider.metrics.iter().find(|m| m.label.contains("5h")) {
            summary_parts.push(format!("{}: {}", short_name, first_metric.value));
        }
    }

    let tooltip = if summary_parts.is_empty() {
        "AI Arsenal".to_string()
    } else {
        format!("AI Arsenal — {}", summary_parts.join(" • "))
    };

    (selected_fraction, false, tooltip)
}

pub fn update_tray_appearance(
    app: &AppHandle,
    providers: &[ProviderSnapshot],
    settings: &AppSettings,
) {
    let (fraction, is_error, tooltip) = find_tray_metric(providers, &settings.tray_metric);
    if let Some(tray) = app.tray_by_id(TRAY_ID) {
        let icon = render_quota_tray_icon(fraction, is_error);
        let _ = tray.set_icon(Some(icon));
        let _ = tray.set_tooltip(Some(tooltip));
    }
}

pub async fn poll_once(app: &AppHandle) -> DashboardPayload {
    let state = app.state::<AppState>();
    // Serialize polls so manual refresh + timer + file watcher never overlap
    let _flight_guard = state.poll_lock.lock().await;

    let settings_snapshot = {
        let guard = state.inner.lock().await;
        guard.settings.clone()
    };

    let live_providers = build_live_providers();
    let mut handles = Vec::with_capacity(live_providers.len());
    for provider in live_providers {
        let cfg = settings_snapshot.clone();
        handles.push(tokio::spawn(async move { provider.fetch(&cfg).await }));
    }

    let mut snapshots = Vec::with_capacity(handles.len());
    for h in handles {
        if let Ok(snap) = h.await {
            snapshots.push(snap);
        }
    }

    let now_str = Utc::now().to_rfc3339();
    let mut alerts_to_send: Vec<(String, String)> = Vec::new();

    {
        let mut guard = state.inner.lock().await;
        guard.providers = snapshots.clone();
        guard.last_poll_at = Some(now_str);

        let mut history_clone = std::mem::take(&mut guard.history);
        guard
            .storage
            .append_snapshot_history(&mut history_clone, &snapshots);
        guard.history = history_clone;

        if guard.settings.notifications_enabled {
            let warn_pct = guard.settings.warn_threshold_pct as f64;
            let crit_pct = guard.settings.critical_threshold_pct as f64;

            for provider in &snapshots {
                if provider.status != "ok" {
                    continue;
                }
                for group in &provider.groups {
                    for bucket in &group.buckets {
                        // Never fire alerts for stale/expired windows
                        if bucket.expired {
                            guard.alert_levels_sent.insert(bucket.id.clone(), 0);
                            continue;
                        }
                        let rem_pct = bucket.remaining_fraction * 100.0;
                        let prev_level = *guard.alert_levels_sent.get(&bucket.id).unwrap_or(&0);

                        if rem_pct <= crit_pct && prev_level < 2 {
                            guard.alert_levels_sent.insert(bucket.id.clone(), 2);
                            alerts_to_send.push((
                                format!(
                                    "Critical: {} — {} ({})",
                                    provider.name, group.name, bucket.window
                                ),
                                format!(
                                    "Only {:.0}% remaining on {} ({}).",
                                    rem_pct, group.name, bucket.name
                                ),
                            ));
                        } else if rem_pct <= warn_pct && rem_pct > crit_pct && prev_level < 1 {
                            guard.alert_levels_sent.insert(bucket.id.clone(), 1);
                            alerts_to_send.push((
                                format!(
                                    "Low Quota: {} — {} ({})",
                                    provider.name, group.name, bucket.window
                                ),
                                format!(
                                    "{:.0}% remaining on {} ({}).",
                                    rem_pct, group.name, bucket.name
                                ),
                            ));
                        } else if rem_pct > warn_pct + 5.0 && prev_level > 0 {
                            guard.alert_levels_sent.insert(bucket.id.clone(), 0);
                        }
                    }
                }
            }
        }
    }

    update_tray_appearance(app, &snapshots, &settings_snapshot);

    for (title, body) in alerts_to_send {
        let _ = app.notification().builder().title(title).body(body).show();
    }

    let payload = state.build_payload(app).await;
    let _ = app.emit(EVENT_STATE_UPDATED, &payload);
    payload
}

/// Lightweight 1-second metadata stat on `~/.claude/ai-arsenal-claude-telemetry.json`
/// so Claude Code quota updates appear within <1s of every prompt without waiting for the 60s poll.
fn spawn_claude_telemetry_watcher(app: AppHandle) {
    tauri::async_runtime::spawn(async move {
        let Some(path) = telemetry_file_path() else {
            return;
        };
        let mut last_mtime: Option<SystemTime> = fs::metadata(&path).and_then(|m| m.modified()).ok();

        loop {
            tokio::time::sleep(Duration::from_secs(1)).await;
            let cur_mtime = fs::metadata(&path).and_then(|m| m.modified()).ok();
            if cur_mtime.is_some() && cur_mtime != last_mtime {
                last_mtime = cur_mtime;
                let state = app.state::<AppState>();
                state.poll_trigger.notify_one();
            }
        }
    });
}

pub fn spawn_background_poller(app: AppHandle) {
    spawn_claude_telemetry_watcher(app.clone());

    tauri::async_runtime::spawn(async move {
        let _ = poll_once(&app).await;

        loop {
            let (interval_secs, notify) = {
                let state = app.state::<AppState>();
                let guard = state.inner.lock().await;
                (
                    guard.settings.poll_interval_secs.max(15),
                    state.poll_trigger.clone(),
                )
            };

            tokio::select! {
                _ = tokio::time::sleep(Duration::from_secs(interval_secs)) => {}
                _ = notify.notified() => {}
            }

            let _ = poll_once(&app).await;
        }
    });
}
