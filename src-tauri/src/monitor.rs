use std::collections::HashMap;
use std::fs;
use std::sync::Arc;
use std::time::{Duration, Instant, SystemTime};

use chrono::Utc;
use tauri::menu::{CheckMenuItem, MenuItem};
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
    /// Tracks alert state per bucket_id (or manual service id): 0 = ok, 1 = warn, 2 = critical
    pub alert_levels_sent: HashMap<String, u8>,
    pub autostart_menu_item: Option<CheckMenuItem<Wry>>,
    pub tray_summary_item: Option<MenuItem<Wry>>,
    /// Timestamp of the last focus-loss hide to prevent tray click bounce-reopen
    pub last_blur_hide_at: Option<Instant>,
}

pub struct AppState {
    pub inner: Mutex<SharedInner>,
    pub poll_trigger: Arc<Notify>,
    /// Single-flight lock prevents overlapping poll runs & duplicate history rows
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
                tray_summary_item: None,
                last_blur_hide_at: None,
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

fn summarize_providers(providers: &[ProviderSnapshot]) -> String {
    let mut parts = Vec::new();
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
            parts.push(format!(
                "{}: {}%",
                short_name,
                (min_p * 100.0).round() as i32
            ));
        } else if let Some(first_metric) = provider.metrics.iter().find(|m| m.label.contains("5h")) {
            parts.push(format!("{}: {}", short_name, first_metric.value));
        }
    }
    parts.join(" • ")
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

    let summary = summarize_providers(providers);
    let tooltip = if summary.is_empty() {
        "AI Arsenal".to_string()
    } else {
        format!("AI Arsenal — {}", summary)
    };

    (selected_fraction, false, tooltip)
}

pub fn update_tray_appearance(
    app: &AppHandle,
    providers: &[ProviderSnapshot],
    settings: &AppSettings,
    summary_menu_item: Option<&MenuItem<Wry>>,
) {
    let (fraction, is_error, tooltip) = find_tray_metric(providers, &settings.tray_metric);
    if let Some(tray) = app.tray_by_id(TRAY_ID) {
        let icon = render_quota_tray_icon(fraction, is_error);
        let _ = tray.set_icon(Some(icon));
        let _ = tray.set_tooltip(Some(tooltip));
    }

    if let Some(item) = summary_menu_item {
        let summary = summarize_providers(providers);
        let text = if summary.is_empty() {
            "Live Quota: Loading...".to_string()
        } else {
            summary
        };
        let _ = item.set_text(text);
    }
}

pub fn check_manual_service_alert(
    app: &AppHandle,
    svc: &ManualService,
    notifications_enabled: bool,
    alert_levels: &mut HashMap<String, u8>,
) {
    if !notifications_enabled {
        return;
    }
    let Some(threshold) = svc.alert_below_pct else {
        alert_levels.remove(&format!("manual:{}", svc.id));
        return;
    };
    let ratio = (svc.current_value / svc.max_value.max(1.0)).clamp(0.0, 1.0);
    let remaining_pct = if svc.display_mode == "used" {
        (1.0 - ratio) * 100.0
    } else {
        ratio * 100.0
    };
    let key = format!("manual:{}", svc.id);
    let prev = *alert_levels.get(&key).unwrap_or(&0);
    if remaining_pct <= threshold as f64 && prev < 1 {
        alert_levels.insert(key, 1);
        let _ = app
            .notification()
            .builder()
            .title(format!("Low Balance: {}", svc.name))
            .body(format!(
                "{:.0}% remaining (threshold {}%).",
                remaining_pct, threshold
            ))
            .show();
    } else if remaining_pct > (threshold as f64 + 5.0) && prev > 0 {
        alert_levels.insert(key, 0);
    }
}

async fn apply_snapshots(app: &AppHandle, snapshots: Vec<ProviderSnapshot>) -> DashboardPayload {
    let state = app.state::<AppState>();
    let now_str = Utc::now().to_rfc3339();
    let mut alerts_to_send: Vec<(String, String)> = Vec::new();
    let (settings_snapshot, summary_item) = {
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

        (guard.settings.clone(), guard.tray_summary_item.clone())
    };

    update_tray_appearance(
        app,
        &snapshots,
        &settings_snapshot,
        summary_item.as_ref(),
    );

    for (title, body) in alerts_to_send {
        let _ = app.notification().builder().title(title).body(body).show();
    }

    let payload = state.build_payload(app).await;
    let _ = app.emit(EVENT_STATE_UPDATED, &payload);
    payload
}

pub async fn poll_once(app: &AppHandle) -> DashboardPayload {
    let state = app.state::<AppState>();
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

    apply_snapshots(app, snapshots).await
}

/// Fast-path refresh for a single provider (e.g. Claude statusline telemetry update)
/// without re-running `agy.exe` or Codex RPC.
pub async fn poll_single_provider(app: &AppHandle, provider_id: &str) -> DashboardPayload {
    let state = app.state::<AppState>();
    let _flight_guard = state.poll_lock.lock().await;

    let (settings_snapshot, mut existing) = {
        let guard = state.inner.lock().await;
        (guard.settings.clone(), guard.providers.clone())
    };

    if let Some(provider) = build_live_providers()
        .into_iter()
        .find(|p| p.id() == provider_id)
    {
        let updated = provider.fetch(&settings_snapshot).await;
        if let Some(slot) = existing.iter_mut().find(|p| p.id == provider_id) {
            *slot = updated;
        } else {
            existing.push(updated);
        }
    }

    apply_snapshots(app, existing).await
}

/// Lightweight 1-second mtime watcher on `~/.claude/ai-arsenal-claude-telemetry.json`
/// with a 2-second debounce so Claude updates appear immediately without spawning `agy` or `codex`.
fn spawn_claude_telemetry_watcher(app: AppHandle) {
    tauri::async_runtime::spawn(async move {
        let Some(path) = telemetry_file_path() else {
            return;
        };
        let mut last_mtime: Option<SystemTime> = fs::metadata(&path).and_then(|m| m.modified()).ok();
        let mut last_refresh = Instant::now() - Duration::from_secs(10);

        loop {
            tokio::time::sleep(Duration::from_secs(1)).await;
            let cur_mtime = fs::metadata(&path).and_then(|m| m.modified()).ok();
            if cur_mtime.is_some()
                && cur_mtime != last_mtime
                && last_refresh.elapsed() >= Duration::from_secs(2)
            {
                last_mtime = cur_mtime;
                last_refresh = Instant::now();
                let _ = poll_single_provider(&app, "claude").await;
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
