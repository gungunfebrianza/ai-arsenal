use std::collections::{HashMap, HashSet};
use std::fs;
use std::sync::{Arc, Mutex as StdMutex, OnceLock};
use std::time::{Duration, Instant, SystemTime};

use chrono::{DateTime, Local, Utc};
use notify::event::ModifyKind;
use notify::{Event, EventKind, RecursiveMode, Watcher};
use tauri::menu::{CheckMenuItem, MenuItem};
use tauri::{AppHandle, Emitter, Manager, Wry};
use tauri_plugin_autostart::ManagerExt;
use tauri_plugin_notification::NotificationExt;
use tokio::sync::{mpsc, Mutex, Notify};

use crate::models::{
    AppSettings, BurnRateStats, CliDiagnostic, DashboardPayload, ExpiringQuotaInfo, HistorySample,
    ManualService, ProviderSnapshot, QuotaBucket, ResetReminderState,
};
use crate::providers::balances::fetch_optional_api_balances;
use crate::providers::{build_live_providers, collect_cli_diagnostics};
use crate::providers::claude::{
    is_bridge_installed, telemetry_file_path, upgrade_bridge_plugin_if_outdated, TELEMETRY_FILENAME,
};
use crate::sound::{play_notification_sound, SoundCue};
use crate::storage::{compute_burn_rates, AppStorage};
use crate::tray_icon::render_quota_tray_icon;

pub const TRAY_ID: &str = "ai-arsenal-tray";
pub const EVENT_STATE_UPDATED: &str = "arsenal://state-updated";
pub const EVENT_VISIBILITY_CHANGED: &str = "arsenal://visibility";
pub const ACTION_TYPE_QUOTA_ALERT: &str = "ai-arsenal-quota-alert";

/// Maximum reset_time jitter (seconds) treated as the same reset cycle (30 minutes).
const RESET_CYCLE_TOLERANCE_SECS: i64 = 1_800;

#[derive(Default)]
struct TrayRenderCache {
    icon_key: Option<(Option<u32>, bool, bool)>,
    tooltip: Option<String>,
    summary_text: Option<String>,
    reset_text: Option<String>,
    notifications_checked: Option<bool>,
    sound_checked: Option<bool>,
    reset_reminders_checked: Option<bool>,
}

static TRAY_CACHE: OnceLock<StdMutex<TrayRenderCache>> = OnceLock::new();

fn tray_cache() -> &'static StdMutex<TrayRenderCache> {
    TRAY_CACHE.get_or_init(|| StdMutex::new(TrayRenderCache::default()))
}

#[derive(Clone, Default)]
pub struct TrayMenuHandles {
    pub summary_item: Option<MenuItem<Wry>>,
    pub reset_item: Option<MenuItem<Wry>>,
    pub notifications_item: Option<CheckMenuItem<Wry>>,
    pub sound_item: Option<CheckMenuItem<Wry>>,
    pub reset_reminders_item: Option<CheckMenuItem<Wry>>,
}

pub struct SharedInner {
    pub storage: AppStorage,
    pub revision: u64,
    pub providers: Vec<ProviderSnapshot>,
    pub manual_services: Vec<ManualService>,
    pub history: Vec<HistorySample>,
    pub cached_burn_rates: Vec<BurnRateStats>,
    pub cli_diagnostics: Vec<CliDiagnostic>,
    pub settings: AppSettings,
    pub last_poll_at: Option<String>,
    pub autostart_enabled_cache: Option<bool>,
    pub claude_bridge_installed_cache: bool,
    /// Tracks alert state per bucket_id (or manual service id): 0 = ok, 1 = warn, 2 = critical
    pub alert_levels_sent: HashMap<String, u8>,
    /// Persisted reset-reminder milestones per bucket_id (72h, 48h, 24h, 12h..1h)
    pub reset_reminders_sent: HashMap<String, ResetReminderState>,
    /// Last epoch-secs a stale check-in nudge was sent per manual service id
    pub stale_checkins_sent: HashMap<String, i64>,
    pub autostart_menu_item: Option<CheckMenuItem<Wry>>,
    pub tray_handles: TrayMenuHandles,
    /// Timestamp of the last focus-loss hide to prevent tray click bounce-reopen
    pub last_blur_hide_at: Option<Instant>,
    /// Temporarily suppresses focus-loss auto-hide while an OS modal dialog (e.g. Import file picker) is open
    pub suppress_blur_hide_until: Option<Instant>,
}

pub struct AppState {
    pub inner: Mutex<SharedInner>,
    /// Serializes read-modify-persist-commit operations across settings & manual services
    /// without holding `inner` during blocking disk `sync_all()` writes.
    pub write_lock: Mutex<()>,
    pub poll_trigger: Arc<Notify>,
    pub watcher_trigger: Arc<Notify>,
    /// Single-flight lock prevents overlapping poll runs & duplicate history rows
    pub poll_lock: Mutex<()>,
}

impl AppState {
    pub fn new(storage: AppStorage) -> Self {
        let settings = storage.load_settings();
        let manual_services = storage.load_manual_services();
        let history = storage.load_history();
        let cached_burn_rates = compute_burn_rates(&history);
        let cli_diagnostics = collect_cli_diagnostics(&settings);
        let reset_reminders_sent = storage.load_reset_reminder_state();
        let stale_checkins_sent = storage.load_stale_checkins();
        upgrade_bridge_plugin_if_outdated();
        let claude_bridge_installed_cache = is_bridge_installed();
        Self {
            inner: Mutex::new(SharedInner {
                storage,
                revision: 1,
                providers: Vec::new(),
                manual_services,
                history,
                cached_burn_rates,
                cli_diagnostics,
                settings,
                last_poll_at: None,
                autostart_enabled_cache: None,
                claude_bridge_installed_cache,
                alert_levels_sent: HashMap::new(),
                reset_reminders_sent,
                stale_checkins_sent,
                autostart_menu_item: None,
                tray_handles: TrayMenuHandles::default(),
                last_blur_hide_at: None,
                suppress_blur_hide_until: None,
            }),
            write_lock: Mutex::new(()),
            poll_trigger: Arc::new(Notify::new()),
            watcher_trigger: Arc::new(Notify::new()),
            poll_lock: Mutex::new(()),
        }
    }

    pub async fn build_payload(&self, app: &AppHandle) -> DashboardPayload {
        let mut guard = self.inner.lock().await;
        let autostart_enabled = match guard.autostart_enabled_cache {
            Some(v) => v,
            None => {
                let v = app.autolaunch().is_enabled().unwrap_or(false);
                guard.autostart_enabled_cache = Some(v);
                v
            }
        };
        let expiring_quotas = collect_all_expiring_quotas(
            &guard.providers,
            &guard.manual_services,
            &guard.settings,
            Utc::now(),
        );
        DashboardPayload {
            revision: guard.revision,
            providers: guard.providers.clone(),
            manual_services: guard.manual_services.clone(),
            burn_rates: guard.cached_burn_rates.clone(),
            expiring_quotas,
            cli_diagnostics: guard.cli_diagnostics.clone(),
            settings: guard.settings.clone(),
            autostart_enabled,
            claude_bridge_installed: guard.claude_bridge_installed_cache,
            last_poll_at: guard.last_poll_at.clone(),
        }
    }
}

/// Returns `true` for long-cycle quota buckets (weekly, monthly, daily >= 24h)
/// that qualify for the 24h / 12h / hourly-final-12h unused-quota reminders.
/// Excludes short rolling windows like 5-hour limits so users aren't spammed hourly 24/7.
pub fn is_long_reset_window(bucket: &QuotaBucket) -> bool {
    let w = bucket.window.trim().to_ascii_lowercase();
    if matches!(
        w.as_str(),
        "weekly" | "monthly" | "daily" | "7d" | "30d" | "1d"
    ) {
        return true;
    }
    if let Some(days) = w.strip_suffix('d').and_then(|n| n.parse::<u64>().ok()) {
        return days >= 1;
    }
    if let Some(hours) = w.strip_suffix('h').and_then(|n| n.parse::<u64>().ok()) {
        return hours >= 24;
    }
    let name_lower = bucket.name.to_ascii_lowercase();
    name_lower.contains("week")
        || name_lower.contains("month")
        || name_lower.contains("7-day")
        || name_lower.contains("7 day")
}

/// Maps remaining seconds until reset into the notification milestone hour:
/// - `(48h, 72h]` -> `Some(72)` (3 days before reset, when `lead_hours >= 72`)
/// - `(24h, 48h]` -> `Some(48)` (2 days before reset, when `lead_hours >= 48`)
/// - `(12h, 24h]` -> `Some(24)` (1 day before reset)
/// - `(0h, 12h]`  -> `Some(12)` down to `Some(1)` (12h before reset, then every hour for the last 12h)
/// - `<= 0` or `> lead_hours` -> `None`
pub fn compute_reset_milestone_hour_with_lead(
    secs_until_reset: i64,
    lead_hours: u8,
) -> Option<u8> {
    let max_secs = (lead_hours.max(24) as i64) * 3_600;
    if secs_until_reset <= 0 || secs_until_reset > max_secs {
        return None;
    }
    if secs_until_reset > 172_800 {
        Some(72)
    } else if secs_until_reset > 86_400 {
        Some(48)
    } else if secs_until_reset > 43_200 {
        Some(24)
    } else {
        let hour_slot = ((secs_until_reset + 3_599) / 3_600).clamp(1, 12) as u8;
        Some(hour_slot)
    }
}

pub fn compute_reset_milestone_hour(secs_until_reset: i64) -> Option<u8> {
    compute_reset_milestone_hour_with_lead(secs_until_reset, 24)
}

fn format_manual_remaining_label(svc: &ManualService, remaining_val: f64) -> String {
    match svc.unit.as_str() {
        "usd" => format!("${:.2} left", remaining_val),
        "credits" => format!("{} cr left", remaining_val.round() as i64),
        "requests" => format!("{} req left", remaining_val.round() as i64),
        _ => format!("{:.0}% left", remaining_val),
    }
}

/// Collects all live coding-agent buckets AND manual AI credit/balance services
/// that still have unused quota/credits within 24 hours of reset/expiry.
pub fn collect_all_expiring_quotas(
    providers: &[ProviderSnapshot],
    manual_services: &[ManualService],
    settings: &AppSettings,
    now: DateTime<Utc>,
) -> Vec<ExpiringQuotaInfo> {
    let min_pct = settings.reset_reminder_min_remaining_pct.clamp(1, 95) as f64;
    let mut items = Vec::new();

    for provider in providers {
        if provider.status != "ok" {
            continue;
        }
        for group in &provider.groups {
            for bucket in &group.buckets {
                if bucket.expired || !is_long_reset_window(bucket) {
                    continue;
                }
                let rem_pct = (bucket.remaining_fraction * 100.0).clamp(0.0, 100.0);
                if rem_pct < min_pct {
                    continue;
                }
                let Some(ref reset_str) = bucket.reset_time else {
                    continue;
                };
                let Ok(reset_dt) = DateTime::parse_from_rfc3339(reset_str) else {
                    continue;
                };
                let secs_left = (reset_dt.with_timezone(&Utc) - now).num_seconds();
                let Some(milestone_hour) = compute_reset_milestone_hour(secs_left) else {
                    continue;
                };

                items.push(ExpiringQuotaInfo {
                    provider_id: provider.id.clone(),
                    provider_name: provider.name.clone(),
                    group_name: group.name.clone(),
                    bucket_id: bucket.id.clone(),
                    bucket_name: bucket.name.clone(),
                    remaining_pct: rem_pct.round() as u32,
                    reset_time: reset_str.clone(),
                    secs_until_reset: secs_left,
                    milestone_hour,
                });
            }
        }
    }

    for svc in manual_services {
        if !svc.remind_before_reset {
            continue;
        }
        let Some(ref reset_str) = svc.reset_at else {
            continue;
        };
        let Ok(reset_dt) = DateTime::parse_from_rfc3339(reset_str) else {
            continue;
        };
        let secs_left = (reset_dt.with_timezone(&Utc) - now).num_seconds();
        let lead = if svc.reminder_lead_hours >= 72 {
            72
        } else if svc.reminder_lead_hours >= 48 {
            48
        } else {
            24
        };
        let Some(milestone_hour) = compute_reset_milestone_hour_with_lead(secs_left, lead) else {
            continue;
        };
        let safe_max = svc.max_value.max(1.0);
        let ratio = (svc.current_value / safe_max).clamp(0.0, 1.0);
        let rem_ratio = if svc.display_mode == "used" {
            1.0 - ratio
        } else {
            ratio
        };
        let rem_pct = (rem_ratio * 100.0).clamp(0.0, 100.0);
        if rem_pct < min_pct {
            continue;
        }
        let rem_val = (rem_ratio * safe_max).max(0.0);
        let group_name = if svc.subtitle.trim().is_empty() {
            "Credits / Balance".to_string()
        } else {
            svc.subtitle.clone()
        };

        items.push(ExpiringQuotaInfo {
            provider_id: format!("manual:{}", svc.id),
            provider_name: svc.name.clone(),
            group_name,
            bucket_id: format!("manual:{}", svc.id),
            bucket_name: format_manual_remaining_label(svc, rem_val),
            remaining_pct: rem_pct.round() as u32,
            reset_time: reset_str.clone(),
            secs_until_reset: secs_left,
            milestone_hour,
        });
    }

    items.sort_by_key(|item| item.secs_until_reset);
    items
}

/// Collects all coding-agent buckets that still have unused quota within 24 hours of reset.
#[allow(dead_code)]
pub fn collect_expiring_quotas(
    providers: &[ProviderSnapshot],
    settings: &AppSettings,
    now: DateTime<Utc>,
) -> Vec<ExpiringQuotaInfo> {
    collect_all_expiring_quotas(providers, &[], settings, now)
}

/// Evaluates which unused-quota reset reminders (live + manual AI tools) are due on this
/// poll cycle and updates the persisted deduplication tracker.
pub fn evaluate_all_reset_reminders(
    providers: &[ProviderSnapshot],
    manual_services: &[ManualService],
    settings: &AppSettings,
    now: DateTime<Utc>,
    tracker: &mut HashMap<String, ResetReminderState>,
) -> (Vec<ExpiringQuotaInfo>, bool) {
    let now_epoch = now.timestamp();
    let before_len = tracker.len();
    tracker.retain(|_, state| state.reset_epoch_secs >= now_epoch - 86_400);
    let mut mutated = tracker.len() != before_len;

    if !settings.notifications_enabled || !settings.reset_reminders_enabled {
        return (Vec::new(), mutated);
    }

    let expiring = collect_all_expiring_quotas(providers, manual_services, settings, now);
    let mut due = Vec::new();

    for item in expiring {
        let Ok(reset_dt) = DateTime::parse_from_rfc3339(&item.reset_time) else {
            continue;
        };
        let reset_epoch = reset_dt.with_timezone(&Utc).timestamp();

        let should_fire = match tracker.get(&item.bucket_id) {
            Some(prev) if (reset_epoch - prev.reset_epoch_secs).abs() <= RESET_CYCLE_TOLERANCE_SECS => {
                // Same reset cycle: only fire when we advance to a strictly closer milestone
                // (24 -> 12 -> 11 -> ... -> 1), preventing re-fires from API clock jitter.
                item.milestone_hour < prev.last_milestone_hour
            }
            _ => true,
        };

        if should_fire {
            tracker.insert(
                item.bucket_id.clone(),
                ResetReminderState {
                    reset_epoch_secs: reset_epoch,
                    last_milestone_hour: item.milestone_hour,
                },
            );
            mutated = true;
            due.push(item);
        }
    }

    (due, mutated)
}

#[allow(dead_code)]
pub fn evaluate_reset_reminders(
    providers: &[ProviderSnapshot],
    settings: &AppSettings,
    now: DateTime<Utc>,
    tracker: &mut HashMap<String, ResetReminderState>,
) -> (Vec<ExpiringQuotaInfo>, bool) {
    evaluate_all_reset_reminders(providers, &[], settings, now, tracker)
}

fn format_duration_compact(secs: i64) -> String {
    let clamped = secs.max(0);
    let hours = clamped / 3_600;
    let mins = (clamped % 3_600) / 60;
    if hours > 0 && mins > 0 {
        format!("{}h {}m", hours, mins)
    } else if hours > 0 {
        format!("{}h", hours)
    } else {
        format!("{}m", mins.max(1))
    }
}

fn format_local_reset_hint(reset_iso: &str, now: DateTime<Utc>) -> Option<String> {
    let dt = DateTime::parse_from_rfc3339(reset_iso)
        .ok()?
        .with_timezone(&Local);
    let now_local = now.with_timezone(&Local);
    let time_str = dt.format("%H:%M").to_string();
    let days_diff = (dt.date_naive() - now_local.date_naive()).num_days();
    let label = match days_diff {
        0 => format!("today at {}", time_str),
        1 => format!("tomorrow at {}", time_str),
        _ => format!("{} at {}", dt.format("%a %b %d"), time_str),
    };
    Some(label)
}

fn format_title_window_label(secs_until_reset: i64) -> String {
    if secs_until_reset <= 3_600 {
        "Final Hour Before Reset".to_string()
    } else if secs_until_reset > 48 * 3_600 {
        "3 Days Before Reset".to_string()
    } else if secs_until_reset > 24 * 3_600 {
        "2 Days Before Reset".to_string()
    } else if secs_until_reset >= 23 * 3_600 {
        "1 Day Before Reset".to_string()
    } else if secs_until_reset > 43_200 {
        // Still in the 24h-band (> 12h): never prematurely claim "12 Hours Before Reset"
        let rounded_hours = ((secs_until_reset + 1_800) / 3_600).max(13);
        format!("{}h Left Before Reset", rounded_hours)
    } else {
        let rounded_hours = ((secs_until_reset + 1_800) / 3_600).clamp(1, 12);
        if rounded_hours == 12 {
            "12 Hours Before Reset".to_string()
        } else {
            format!("{}h Left Before Reset", rounded_hours)
        }
    }
}

/// Truncates a string to at most `max_utf16_units` UTF-16 code units (for Windows
/// `NOTIFYICONDATAW.szTip` 127-char limit), appending an ellipsis when truncated.
pub fn truncate_utf16(s: &str, max_utf16_units: usize) -> String {
    if s.encode_utf16().count() <= max_utf16_units {
        return s.to_string();
    }
    if max_utf16_units == 0 {
        return String::new();
    }
    let limit = max_utf16_units.saturating_sub(1);
    let mut out = String::new();
    let mut used = 0usize;
    for ch in s.chars() {
        let len = ch.len_utf16();
        if used + len > limit {
            break;
        }
        out.push(ch);
        used += len;
    }
    while out.ends_with(' ') || out.ends_with('•') {
        out.pop();
    }
    out.push('…');
    out
}

fn short_provider_name(provider_id: &str, fallback: &str) -> String {
    match provider_id {
        "antigravity" => "AGY".to_string(),
        "codex" => "Codex".to_string(),
        "claude" => "Claude".to_string(),
        _ => fallback.to_string(),
    }
}

/// Builds the tray notification title, body, and audio cue for one or more due reset reminders.
pub fn build_reset_reminder_notification(
    due: &[ExpiringQuotaInfo],
    now: DateTime<Utc>,
) -> Option<(String, String, SoundCue)> {
    if due.is_empty() {
        return None;
    }

    let urgent = due.iter().any(|d| d.milestone_hour <= 3);
    let cue = if urgent {
        SoundCue::ResetUrgent
    } else {
        SoundCue::ResetReminder
    };

    if due.len() == 1 {
        let item = &due[0];
        let is_manual = item.provider_id.starts_with("manual:");
        let dur = format_duration_compact(item.secs_until_reset);
        let clock_hint = format_local_reset_hint(&item.reset_time, now)
            .map(|h| format!(" ({})", h))
            .unwrap_or_default();

        let title = format!(
            "{}: {}",
            format_title_window_label(item.secs_until_reset),
            item.provider_name
        );

        let tail = if item.milestone_hour == 12 {
            "Hourly reminders are now active."
        } else if item.milestone_hour <= 3 {
            if is_manual {
                "Use your remaining credits before they reset!"
            } else {
                "Use your remaining quota before it resets!"
            }
        } else if is_manual {
            "Use your unused credits before they expire."
        } else {
            "Use it before the weekly reset."
        };

        let body = if is_manual {
            format!(
                "{} still has {} ({}%) · resets in {}{}. {}",
                item.group_name, item.bucket_name, item.remaining_pct, dur, clock_hint, tail
            )
        } else {
            format!(
                "{} still has {}% unused · resets in {}{}. {}",
                item.group_name, item.remaining_pct, dur, clock_hint, tail
            )
        };

        return Some((title, body, cue));
    }

    let unique_providers: HashSet<&str> = due.iter().map(|d| d.provider_id.as_str()).collect();
    let has_manual = due.iter().any(|d| d.provider_id.starts_with("manual:"));
    let scope = if unique_providers.len() == 1 {
        due[0].provider_name.clone()
    } else if has_manual {
        format!("{} AI tools", unique_providers.len())
    } else {
        format!("{} coding agents", unique_providers.len())
    };

    let min_secs = due
        .iter()
        .map(|d| d.secs_until_reset)
        .min()
        .unwrap_or(86_400);
    let title = format!("{}: {}", format_title_window_label(min_secs), scope);

    let parts: Vec<String> = due
        .iter()
        .map(|d| {
            format!(
                "{} {}% ({})",
                short_provider_name(&d.provider_id, &d.provider_name),
                d.remaining_pct,
                format_duration_compact(d.secs_until_reset)
            )
        })
        .collect();

    let body = format!(
        "Unused quota expiring soon: {}. Use it before reset!",
        parts.join(" • ")
    );

    Some((title, body, cue))
}

fn cue_priority(cue: SoundCue) -> u8 {
    match cue {
        SoundCue::LowQuotaCritical => 4,
        SoundCue::ResetUrgent => 3,
        SoundCue::LowQuotaWarn => 2,
        SoundCue::ResetReminder => 1,
        SoundCue::Test => 0,
    }
}

pub fn dispatch_notification(
    app: &AppHandle,
    title: impl Into<String>,
    body: impl Into<String>,
    cue: Option<SoundCue>,
    settings: &AppSettings,
) -> Result<(), String> {
    if let Some(c) = cue {
        if settings.notification_sound_enabled {
            play_notification_sound(
                &settings.notification_sound_style,
                c,
                settings.notification_sound_volume,
            );
        }
    }

    app.notification()
        .builder()
        .title(title)
        .body(body)
        .action_type_id(ACTION_TYPE_QUOTA_ALERT)
        .show()
        .map_err(|e| {
            #[cfg(target_os = "macos")]
            {
                format!(
                    "Notification failed ({}). Check System Settings → Notifications → AI Arsenal.",
                    e
                )
            }
            #[cfg(not(target_os = "macos"))]
            {
                e.to_string()
            }
        })
}

fn lowest_bucket_in(providers: &[ProviderSnapshot], provider_filter: Option<&str>) -> Option<f64> {
    let min = providers
        .iter()
        .filter(|p| p.status == "ok")
        .filter(|p| provider_filter.map(|f| p.id == f).unwrap_or(true))
        .flat_map(|p| p.groups.iter())
        .flat_map(|g| g.buckets.iter())
        .filter(|b| !b.expired)
        // Exclude synthetic prepaid API balance ref-scale ratios from overall `lowest_all`
        .filter(|b| provider_filter.is_some() || b.window != "prepaid")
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
        let short_name = short_provider_name(&provider.id, &provider.name);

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

fn summarize_expiring(expiring: &[ExpiringQuotaInfo]) -> String {
    expiring
        .iter()
        .take(3)
        .map(|e| {
            format!(
                "{} {}% ({})",
                short_provider_name(&e.provider_id, &e.provider_name),
                e.remaining_pct,
                format_duration_compact(e.secs_until_reset)
            )
        })
        .collect::<Vec<_>>()
        .join(" • ")
}

fn summarize_expiring_compact(expiring: &[ExpiringQuotaInfo]) -> String {
    expiring
        .iter()
        .take(3)
        .map(|e| {
            let hrs = (e.secs_until_reset.max(0) + 1_800) / 3_600;
            let time_label = if hrs >= 1 {
                format!("{}h", hrs)
            } else {
                format!("{}m", (e.secs_until_reset.max(60) / 60).max(1))
            };
            format!(
                "{} {}% ({})",
                short_provider_name(&e.provider_id, &e.provider_name),
                e.remaining_pct,
                time_label
            )
        })
        .collect::<Vec<_>>()
        .join(" • ")
}

fn find_tray_metric(
    providers: &[ProviderSnapshot],
    metric: &str,
    expiring: &[ExpiringQuotaInfo],
    reset_watch_active: bool,
) -> (Option<f64>, bool, String) {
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
    let mut tooltip = if summary.is_empty() {
        "AI Arsenal".to_string()
    } else {
        format!("AI Arsenal — {}", summary)
    };

    if reset_watch_active && !expiring.is_empty() {
        tooltip.push_str(&format!(
            "\nReset Soon: {}",
            summarize_expiring_compact(expiring)
        ));
    }

    // Windows NOTIFYICONDATAW.szTip has a hard 127 UTF-16 code unit limit
    (selected_fraction, false, truncate_utf16(&tooltip, 127))
}

pub fn update_tray_appearance(
    app: &AppHandle,
    providers: &[ProviderSnapshot],
    manual_services: &[ManualService],
    settings: &AppSettings,
    handles: &TrayMenuHandles,
) {
    let reset_watch_active = settings.notifications_enabled && settings.reset_reminders_enabled;
    let expiring = collect_all_expiring_quotas(providers, manual_services, settings, Utc::now());
    let has_reset_alert = reset_watch_active && !expiring.is_empty();
    let (fraction, is_error, tooltip) = find_tray_metric(
        providers,
        &settings.tray_metric,
        &expiring,
        reset_watch_active,
    );

    let icon_key = (
        fraction.map(|f| (f.clamp(0.0, 1.0) * 100.0).round() as u32),
        is_error,
        has_reset_alert,
    );

    let mut cache = tray_cache().lock().unwrap_or_else(|e| e.into_inner());

    if let Some(tray) = app.tray_by_id(TRAY_ID) {
        if cache.icon_key != Some(icon_key) {
            let icon = render_quota_tray_icon(fraction, is_error, has_reset_alert);
            let _ = tray.set_icon(Some(icon));
            cache.icon_key = Some(icon_key);
        }
        if cache.tooltip.as_deref() != Some(tooltip.as_str()) {
            let _ = tray.set_tooltip(Some(tooltip.clone()));
            cache.tooltip = Some(tooltip);
        }
    }

    if let Some(ref item) = handles.summary_item {
        let summary = summarize_providers(providers);
        let text = if summary.is_empty() {
            if is_error {
                "Live Quota: Providers offline".to_string()
            } else {
                "Live Quota: Loading...".to_string()
            }
        } else {
            summary
        };
        if cache.summary_text.as_deref() != Some(text.as_str()) {
            let _ = item.set_text(text.clone());
            cache.summary_text = Some(text);
        }
    }

    if let Some(ref item) = handles.reset_item {
        let text = if !settings.notifications_enabled {
            "Reset Watch: Notifications Off".to_string()
        } else if !settings.reset_reminders_enabled {
            "Reset Watch: Paused".to_string()
        } else if is_error {
            "Reset Watch: Providers offline".to_string()
        } else if !expiring.is_empty() {
            format!("Reset Soon: {}", summarize_expiring(&expiring))
        } else {
            "Reset Watch: No resets within 24h".to_string()
        };
        if cache.reset_text.as_deref() != Some(text.as_str()) {
            let _ = item.set_text(text.clone());
            cache.reset_text = Some(text);
        }
    }

    if let Some(ref item) = handles.notifications_item {
        if cache.notifications_checked != Some(settings.notifications_enabled) {
            let _ = item.set_checked(settings.notifications_enabled);
            cache.notifications_checked = Some(settings.notifications_enabled);
        }
    }

    if let Some(ref item) = handles.sound_item {
        if cache.sound_checked != Some(settings.notification_sound_enabled) {
            let _ = item.set_checked(settings.notification_sound_enabled);
            cache.sound_checked = Some(settings.notification_sound_enabled);
        }
    }

    if let Some(ref item) = handles.reset_reminders_item {
        if cache.reset_reminders_checked != Some(settings.reset_reminders_enabled) {
            let _ = item.set_checked(settings.reset_reminders_enabled);
            cache.reset_reminders_checked = Some(settings.reset_reminders_enabled);
        }
    }
}

pub fn check_manual_service_alert(
    app: &AppHandle,
    svc: &ManualService,
    settings: &AppSettings,
    alert_levels: &mut HashMap<String, u8>,
) {
    if !settings.notifications_enabled {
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
        let _ = dispatch_notification(
            app,
            format!("Low Balance: {}", svc.name),
            format!(
                "{:.0}% remaining (threshold {}%).",
                remaining_pct, threshold
            ),
            Some(SoundCue::LowQuotaWarn),
            settings,
        );
    } else if remaining_pct > (threshold as f64 + 5.0) && prev > 0 {
        alert_levels.insert(key, 0);
    }
}

/// Immediately evaluates manual service reset reminders (called after saving a manual
/// service so reminders inside the lead window fire right away instead of waiting for a poll).
pub async fn evaluate_manual_reminders_now(app: &AppHandle) {
    let state = app.state::<AppState>();
    let now_utc = Utc::now();
    let (storage_handle, reminders_to_save, alert_opt, settings_snap) = {
        let mut guard = state.inner.lock().await;
        let settings_copy = guard.settings.clone();
        let manual_copy = guard.manual_services.clone();
        let (due_resets, state_mutated) = evaluate_all_reset_reminders(
            &[],
            &manual_copy,
            &settings_copy,
            now_utc,
            &mut guard.reset_reminders_sent,
        );
        let reminders_to_save = if state_mutated {
            Some(guard.reset_reminders_sent.clone())
        } else {
            None
        };
        let alert = build_reset_reminder_notification(&due_resets, now_utc);
        (guard.storage.clone(), reminders_to_save, alert, settings_copy)
    };

    if let Some(rem) = reminders_to_save {
        let _ = storage_handle.save_reset_reminder_state_async(rem).await;
    }
    if let Some((title, body, cue)) = alert_opt {
        let _ = dispatch_notification(app, title, body, Some(cue), &settings_snap);
    }
}

async fn apply_snapshots(
    app: &AppHandle,
    snapshots: Vec<ProviderSnapshot>,
    refreshed_provider_id: Option<&str>,
) -> DashboardPayload {
    let state = app.state::<AppState>();
    let now_utc = Utc::now();
    let now_str = now_utc.to_rfc3339();
    let mut alerts_to_send: Vec<(String, String, SoundCue)> = Vec::new();
    let (
        storage_handle,
        history_to_save,
        reminders_to_save,
        checkins_to_save,
        settings_snapshot,
        manual_snapshot,
        tray_handles,
    ) = {
        let mut guard = state.inner.lock().await;
        guard.revision = guard.revision.wrapping_add(1);
        guard.providers = snapshots.clone();
        guard.last_poll_at = Some(now_str);

        // Only record history and evaluate alerts against providers that were freshly fetched
        // on this poll (prevents fast-path Claude refreshes from acting on stale AGY/Codex data).
        let fresh_snapshots: Vec<ProviderSnapshot> = match refreshed_provider_id {
            Some(pid) => snapshots
                .iter()
                .filter(|p| p.id == pid)
                .cloned()
                .collect(),
            None => snapshots.clone(),
        };

        let mut history_clone = std::mem::take(&mut guard.history);
        let history_changed =
            AppStorage::record_snapshot_history(&mut history_clone, &fresh_snapshots);
        let history_to_save = if history_changed {
            guard.cached_burn_rates = compute_burn_rates(&history_clone);
            let seq = guard.storage.next_history_seq();
            Some((seq, history_clone.clone()))
        } else {
            None
        };
        guard.history = history_clone;

        if guard.settings.notifications_enabled {
            let warn_pct = guard.settings.warn_threshold_pct as f64;
            let crit_pct = guard.settings.critical_threshold_pct as f64;

            for provider in &fresh_snapshots {
                if provider.status != "ok" {
                    continue;
                }
                for group in &provider.groups {
                    for bucket in &group.buckets {
                        if bucket.window == "prepaid" {
                            continue;
                        }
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
                                SoundCue::LowQuotaCritical,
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
                                SoundCue::LowQuotaWarn,
                            ));
                        } else if rem_pct > warn_pct + 5.0 && prev_level > 0 {
                            guard.alert_levels_sent.insert(bucket.id.clone(), 0);
                        }
                    }
                }
            }
        }

        // Always call evaluate_all_reset_reminders so expired tracker entries get pruned
        // even when notifications are toggled off (it returns empty due list when off).
        let settings_copy = guard.settings.clone();
        let manual_copy = guard.manual_services.clone();
        let (due_resets, state_mutated) = evaluate_all_reset_reminders(
            &fresh_snapshots,
            &manual_copy,
            &settings_copy,
            now_utc,
            &mut guard.reset_reminders_sent,
        );
        let reminders_to_save = if state_mutated {
            Some(guard.reset_reminders_sent.clone())
        } else {
            None
        };
        if let Some(reset_alert) = build_reset_reminder_notification(&due_resets, now_utc) {
            alerts_to_send.push(reset_alert);
        }

        // Gentle weekly/custom check-in nudges for prepaid balances not updated recently
        let mut checkins_mutated = false;
        let valid_ids: HashSet<&str> = manual_copy.iter().map(|s| s.id.as_str()).collect();
        let before_checkins = guard.stale_checkins_sent.len();
        guard
            .stale_checkins_sent
            .retain(|id, _| valid_ids.contains(id.as_str()));
        if guard.stale_checkins_sent.len() != before_checkins {
            checkins_mutated = true;
        }
        if guard.settings.notifications_enabled {
            let now_epoch = now_utc.timestamp();
            for svc in &manual_copy {
                let Some(stale_days) = svc.stale_checkin_days.filter(|&d| d > 0) else {
                    continue;
                };
                let stale_secs = (stale_days as i64) * 86_400;
                let Ok(updated_dt) = DateTime::parse_from_rfc3339(&svc.updated_at) else {
                    continue;
                };
                let age_secs = now_epoch - updated_dt.with_timezone(&Utc).timestamp();
                if age_secs < stale_secs {
                    continue;
                }
                let last_nudged = guard
                    .stale_checkins_sent
                    .get(&svc.id)
                    .copied()
                    .unwrap_or(0);
                if now_epoch - last_nudged >= stale_secs {
                    guard.stale_checkins_sent.insert(svc.id.clone(), now_epoch);
                    checkins_mutated = true;
                    let days_old = (age_secs / 86_400).max(1);
                    alerts_to_send.push((
                        format!("Balance Check-In: {}", svc.name),
                        format!(
                            "Last updated {}d ago · open AI Arsenal to refresh your {} balance.",
                            days_old, svc.name
                        ),
                        SoundCue::ResetReminder,
                    ));
                }
            }
        }
        let checkins_to_save = if checkins_mutated {
            Some(guard.stale_checkins_sent.clone())
        } else {
            None
        };

        (
            guard.storage.clone(),
            history_to_save,
            reminders_to_save,
            checkins_to_save,
            guard.settings.clone(),
            manual_copy,
            guard.tray_handles.clone(),
        )
    };

    // Persist off-lock on a blocking pool thread so APFS `sync_all()` never stalls Tokio workers;
    // dedicated `AtomicU64` sequence guarantees a delayed poll never overwrites a newer `clear_history`.
    if let Some((seq, hist)) = history_to_save {
        let _ = storage_handle.save_history_async(seq, hist).await;
    }
    if let Some(rem) = reminders_to_save {
        let _ = storage_handle.save_reset_reminder_state_async(rem).await;
    }
    if let Some(checkins) = checkins_to_save {
        let _ = storage_handle.save_stale_checkins_async(checkins).await;
    }

    update_tray_appearance(
        app,
        &snapshots,
        &manual_snapshot,
        &settings_snapshot,
        &tray_handles,
    );

    // Play the single highest-priority sound once per poll batch so alerts never overlap
    let top_cue = alerts_to_send
        .iter()
        .map(|(_, _, cue)| *cue)
        .max_by_key(|c| cue_priority(*c));

    if let Some(cue) = top_cue {
        if settings_snapshot.notification_sound_enabled {
            play_notification_sound(
                &settings_snapshot.notification_sound_style,
                cue,
                settings_snapshot.notification_sound_volume,
            );
        }
    }

    for (title, body, _) in alerts_to_send {
        let _ = dispatch_notification(app, title, body, None, &settings_snapshot);
    }

    let payload = state.build_payload(app).await;
    let _ = app.emit(EVENT_STATE_UPDATED, &payload);
    payload
}

pub async fn poll_once(app: &AppHandle) -> DashboardPayload {
    poll_once_inner(app, true).await
}

pub async fn poll_once_background(app: &AppHandle) -> DashboardPayload {
    poll_once_inner(app, false).await
}

async fn poll_once_inner(app: &AppHandle, force_diagnostics: bool) -> DashboardPayload {
    let state = app.state::<AppState>();
    let _flight_guard = state.poll_lock.lock().await;

    let settings_snapshot = {
        let guard = state.inner.lock().await;
        guard.settings.clone()
    };

    let live_providers = build_live_providers();
    let diag_handle = if force_diagnostics {
        let cfg_for_diag = settings_snapshot.clone();
        Some(tokio::task::spawn_blocking(move || {
            collect_cli_diagnostics(&cfg_for_diag)
        }))
    } else {
        None
    };

    let mut handles = Vec::with_capacity(live_providers.len());
    for provider in live_providers {
        let cfg = settings_snapshot.clone();
        handles.push(tokio::spawn(async move { provider.fetch(&cfg).await }));
    }

    let cfg_for_balances = settings_snapshot.clone();
    let balances_handle =
        tokio::spawn(async move { fetch_optional_api_balances(&cfg_for_balances).await });

    let mut snapshots = Vec::with_capacity(handles.len() + 2);
    for h in handles {
        if let Ok(snap) = h.await {
            snapshots.push(snap);
        }
    }
    if let Ok(extra_snaps) = balances_handle.await {
        snapshots.extend(extra_snaps);
    }

    if let Some(dh) = diag_handle {
        if let Ok(diags) = dh.await {
            let mut guard = state.inner.lock().await;
            guard.cli_diagnostics = diags;
        }
    } else if snapshots.iter().any(|s| s.status != "ok") {
        let cfg_for_diag = settings_snapshot.clone();
        if let Ok(diags) =
            tokio::task::spawn_blocking(move || collect_cli_diagnostics(&cfg_for_diag)).await
        {
            let mut guard = state.inner.lock().await;
            guard.cli_diagnostics = diags;
        }
    }

    apply_snapshots(app, snapshots, None).await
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

    apply_snapshots(app, existing, Some(provider_id)).await
}

/// Zero-polling native OS file watcher (FSEvents on macOS, ReadDirectoryChangesW on
/// Windows, inotify on Linux) watching `~/.claude` for telemetry updates.
/// Produces zero idle wakeups when Claude Code is idle, and reacts in <200ms on prompt.
fn spawn_claude_telemetry_watcher(app: AppHandle) {
    tauri::async_runtime::spawn(async move {
        let Some(telemetry_path) = telemetry_file_path() else {
            return;
        };
        let Some(claude_dir) = telemetry_path.parent().map(|p| p.to_path_buf()) else {
            return;
        };

        let watcher_trigger = {
            let state = app.state::<AppState>();
            state.watcher_trigger.clone()
        };

        // Wait until ~/.claude exists without spinning (re-check gently or when bridge is toggled)
        while !claude_dir.exists() {
            tokio::select! {
                _ = tokio::time::sleep(Duration::from_secs(60)) => {}
                _ = watcher_trigger.notified() => {}
            }
        }

        let (tx, mut rx) = mpsc::channel::<()>(4);
        let target_name = std::ffi::OsStr::new(TELEMETRY_FILENAME).to_os_string();

        let watcher_res = notify::recommended_watcher(move |res: notify::Result<Event>| {
            let Ok(event) = res else {
                return;
            };
            // Ignore metadata-only events (e.g. macOS Spotlight indexing / xattr touches)
            let is_relevant_kind = matches!(
                event.kind,
                EventKind::Create(_)
                    | EventKind::Modify(ModifyKind::Data(_) | ModifyKind::Name(_) | ModifyKind::Any)
                    | EventKind::Any
            );
            if !is_relevant_kind {
                return;
            }
            let touches_telemetry = event
                .paths
                .iter()
                .any(|p| p.file_name() == Some(target_name.as_os_str()));
            if touches_telemetry {
                let _ = tx.try_send(());
            }
        });

        let Ok(mut watcher) = watcher_res else {
            return;
        };

        if watcher
            .watch(&claude_dir, RecursiveMode::NonRecursive)
            .is_err()
        {
            return;
        }

        let read_sig = |p: &std::path::Path| -> Option<(Option<SystemTime>, u64)> {
            fs::metadata(p).ok().map(|m| (m.modified().ok(), m.len()))
        };

        // Keep `watcher` alive for the lifetime of this task while debouncing bursts
        let mut last_sig = read_sig(&telemetry_path);
        let mut last_refresh = Instant::now() - Duration::from_secs(10);
        while rx.recv().await.is_some() {
            // Drain any coalesced events arriving within 250ms (e.g. atomic rename + metadata)
            tokio::time::sleep(Duration::from_millis(250)).await;
            while rx.try_recv().is_ok() {}

            let cur_sig = read_sig(&telemetry_path);
            if cur_sig.is_none() || cur_sig == last_sig {
                continue;
            }

            if last_refresh.elapsed() < Duration::from_secs(1) {
                tokio::time::sleep(Duration::from_secs(1) - last_refresh.elapsed()).await;
                while rx.try_recv().is_ok() {}
            }

            last_sig = read_sig(&telemetry_path);
            last_refresh = Instant::now();
            let _ = poll_single_provider(&app, "claude").await;
        }
        drop(watcher);
    });
}

/// Runs on flyout open to immediately catch up after macOS sleep (if `last_poll_at`
/// is stale past `poll_interval_secs`) and sync Login Items changes made externally
/// in System Settings.
pub fn sync_on_flyout_open(app: AppHandle) {
    tauri::async_runtime::spawn(async move {
        let state = app.state::<AppState>();

        let (last_poll_at, interval_secs, prev_autostart, autostart_item) = {
            let guard = state.inner.lock().await;
            (
                guard.last_poll_at.clone(),
                guard.settings.poll_interval_secs.max(15),
                guard.autostart_enabled_cache,
                guard.autostart_menu_item.clone(),
            )
        };

        let is_stale = last_poll_at
            .as_deref()
            .and_then(|s| DateTime::parse_from_rfc3339(s).ok())
            .map(|dt| (Utc::now() - dt.with_timezone(&Utc)).num_seconds() >= interval_secs as i64)
            .unwrap_or(false);
        if is_stale {
            state.poll_trigger.notify_one();
        }

        // Refresh autostart state off Tokio worker thread in case user toggled macOS Login Items
        let app_for_auto = app.clone();
        let actual_autostart = tokio::task::spawn_blocking(move || {
            app_for_auto.autolaunch().is_enabled().unwrap_or(false)
        })
        .await
        .ok();

        if let Some(actual) = actual_autostart {
            if prev_autostart != Some(actual) {
                {
                    let mut guard = state.inner.lock().await;
                    guard.autostart_enabled_cache = Some(actual);
                    guard.revision = guard.revision.wrapping_add(1);
                }
                if let Some(ref item) = autostart_item {
                    let _ = item.set_checked(actual);
                }
                let payload = state.build_payload(&app).await;
                let _ = app.emit(EVENT_STATE_UPDATED, &payload);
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

            // Sleep in <=120s slices when interval > 2m so waking from macOS sleep catches
            // wall-clock drift without excessive idle wakeups (opening the flyout refreshes immediately).
            let deadline_utc = Utc::now() + chrono::Duration::seconds(interval_secs as i64);
            loop {
                let remaining_secs = (deadline_utc - Utc::now()).num_seconds();
                if remaining_secs <= 0 {
                    break;
                }
                let slice = Duration::from_secs((remaining_secs as u64).min(120));
                tokio::select! {
                    _ = tokio::time::sleep(slice) => {}
                    _ = notify.notified() => break,
                }
            }

            let _ = poll_once_background(&app).await;
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::QuotaGroup;
    use chrono::Duration as ChronoDuration;

    fn make_provider(
        id: &str,
        name: &str,
        bucket_id: &str,
        window: &str,
        remaining_fraction: f64,
        reset_time: Option<String>,
    ) -> ProviderSnapshot {
        ProviderSnapshot {
            id: id.to_string(),
            name: name.to_string(),
            kind: "live".to_string(),
            status: "ok".to_string(),
            badge: None,
            source_label: None,
            error: None,
            description: None,
            accent_color: "#10b981".to_string(),
            groups: vec![QuotaGroup {
                id: format!("{}-group", id),
                name: format!("{} Quota", name),
                description: None,
                buckets: vec![QuotaBucket {
                    id: bucket_id.to_string(),
                    name: if window == "weekly" {
                        "Weekly Limit Remaining".to_string()
                    } else {
                        "Five Hour Limit Remaining".to_string()
                    },
                    description: None,
                    window: window.to_string(),
                    remaining_fraction,
                    reset_time,
                    expired: false,
                }],
            }],
            metrics: Vec::new(),
            daily_activity: Vec::new(),
            updated_at: Utc::now().to_rfc3339(),
        }
    }

    #[test]
    fn milestone_mapping_covers_24h_12h_and_every_final_hour() {
        assert_eq!(compute_reset_milestone_hour(86_401), None);
        assert_eq!(compute_reset_milestone_hour(86_400), Some(24));
        assert_eq!(compute_reset_milestone_hour(86_340), Some(24)); // 23h 59m
        assert_eq!(compute_reset_milestone_hour(43_201), Some(24)); // 12h 00m 01s
        assert_eq!(compute_reset_milestone_hour(43_200), Some(12)); // 12h 00m 00s
        assert_eq!(compute_reset_milestone_hour(43_140), Some(12)); // 11h 59m
        assert_eq!(compute_reset_milestone_hour(39_601), Some(12)); // 11h 00m 01s
        assert_eq!(compute_reset_milestone_hour(39_600), Some(11)); // 11h 00m 00s
        assert_eq!(compute_reset_milestone_hour(39_540), Some(11)); // 10h 59m
        assert_eq!(compute_reset_milestone_hour(7_200), Some(2)); // 2h 00m
        assert_eq!(compute_reset_milestone_hour(3_601), Some(2)); // 1h 00m 01s
        assert_eq!(compute_reset_milestone_hour(3_600), Some(1)); // 1h 00m 00s
        assert_eq!(compute_reset_milestone_hour(60), Some(1)); // 1m left
        assert_eq!(compute_reset_milestone_hour(0), None);
        assert_eq!(compute_reset_milestone_hour(-10), None);
    }

    #[test]
    fn fires_once_at_24h_once_at_12h_and_every_hour_for_last_12_hours() {
        let settings = AppSettings::default();
        let reset_at = Utc::now() + ChronoDuration::hours(30);
        let reset_str = reset_at.to_rfc3339();
        let mut tracker = HashMap::new();

        // Simulate polling every 15 minutes from 26h before reset down to 0h
        let mut fired_milestones: Vec<u8> = Vec::new();
        for mins_left in (1..=26 * 60).rev().step_by(15) {
            let now = reset_at - ChronoDuration::minutes(mins_left);
            let providers = vec![make_provider(
                "antigravity",
                "Antigravity",
                "gemini-weekly",
                "weekly",
                0.75,
                Some(reset_str.clone()),
            )];
            let (due, _) = evaluate_reset_reminders(&providers, &settings, now, &mut tracker);
            for item in due {
                fired_milestones.push(item.milestone_hour);
            }
        }

        // Expect exact sequence: 24, 12, 11, 10, 9, 8, 7, 6, 5, 4, 3, 2, 1
        assert_eq!(
            fired_milestones,
            vec![24, 12, 11, 10, 9, 8, 7, 6, 5, 4, 3, 2, 1]
        );
    }

    #[test]
    fn ignores_5h_windows_and_zero_remaining_usage() {
        let settings = AppSettings::default();
        let now = Utc::now();
        let reset_in_4h = (now + ChronoDuration::hours(4)).to_rfc3339();
        let mut tracker = HashMap::new();

        let providers = vec![
            make_provider(
                "antigravity",
                "Antigravity",
                "gemini-5h",
                "5h",
                0.90,
                Some(reset_in_4h.clone()),
            ),
            make_provider(
                "codex",
                "OpenAI Codex",
                "codex-weekly",
                "weekly",
                0.0,
                Some(reset_in_4h),
            ),
        ];

        let (due, _) = evaluate_reset_reminders(&providers, &settings, now, &mut tracker);
        assert!(due.is_empty());
    }

    #[test]
    fn tolerates_api_reset_time_jitter_without_refiring_and_resets_on_new_cycle() {
        let settings = AppSettings::default();
        let now = Utc::now();
        let reset1 = now + ChronoDuration::hours(11) + ChronoDuration::minutes(55);
        let mut tracker = HashMap::new();

        let p1 = vec![make_provider(
            "claude",
            "Claude Code",
            "claude-weekly",
            "weekly",
            0.50,
            Some(reset1.to_rfc3339()),
        )];
        let (due1, mutated1) = evaluate_reset_reminders(&p1, &settings, now, &mut tracker);
        assert_eq!(due1.len(), 1);
        assert_eq!(due1[0].milestone_hour, 12);
        assert!(mutated1);

        // API jitters reset_time by +90 seconds: still same cycle & same milestone -> must NOT re-fire
        let jittered = reset1 + ChronoDuration::seconds(90);
        let p2 = vec![make_provider(
            "claude",
            "Claude Code",
            "claude-weekly",
            "weekly",
            0.50,
            Some(jittered.to_rfc3339()),
        )];
        let (due2, _) = evaluate_reset_reminders(&p2, &settings, now, &mut tracker);
        assert!(due2.is_empty());

        // Next week's reset cycle (+7 days) entering 24h window -> MUST fire again!
        let next_week_reset = reset1 + ChronoDuration::days(7);
        let now_next_week = next_week_reset - ChronoDuration::hours(23);
        let p3 = vec![make_provider(
            "claude",
            "Claude Code",
            "claude-weekly",
            "weekly",
            0.80,
            Some(next_week_reset.to_rfc3339()),
        )];
        let (due3, _) = evaluate_reset_reminders(&p3, &settings, now_next_week, &mut tracker);
        assert_eq!(due3.len(), 1);
        assert_eq!(due3[0].milestone_hour, 24);
    }

    #[test]
    fn tracks_all_three_coding_agents_and_groups_simultaneous_alerts() {
        let settings = AppSettings::default();
        let now = Utc::now();
        let mut tracker = HashMap::new();

        let providers = vec![
            make_provider(
                "antigravity",
                "Antigravity",
                "gemini-weekly",
                "weekly",
                0.92,
                Some((now + ChronoDuration::hours(23)).to_rfc3339()),
            ),
            make_provider(
                "codex",
                "OpenAI Codex",
                "codex-weekly",
                "weekly",
                0.55,
                Some((now + ChronoDuration::hours(11) + ChronoDuration::minutes(30)).to_rfc3339()),
            ),
            make_provider(
                "claude",
                "Claude Code",
                "claude-weekly",
                "weekly",
                0.44,
                Some((now + ChronoDuration::hours(2) + ChronoDuration::minutes(10)).to_rfc3339()),
            ),
        ];

        let (due, _) = evaluate_reset_reminders(&providers, &settings, now, &mut tracker);
        assert_eq!(due.len(), 3);
        // Sorted most urgent first: Claude (3h) -> Codex (12h) -> Antigravity (24h)
        assert_eq!(due[0].provider_id, "claude");
        assert_eq!(due[0].milestone_hour, 3);
        assert_eq!(due[1].provider_id, "codex");
        assert_eq!(due[1].milestone_hour, 12);
        assert_eq!(due[2].provider_id, "antigravity");
        assert_eq!(due[2].milestone_hour, 24);

        let (title, body, cue) = build_reset_reminder_notification(&due, now).unwrap();
        assert!(title.contains("3 coding agents"));
        assert!(title.contains("2h Left Before Reset"));
        assert!(body.contains("Claude 44%"));
        assert!(body.contains("Codex 55%"));
        assert!(body.contains("AGY 92%"));
        assert_eq!(cue, SoundCue::ResetUrgent);
    }

    #[test]
    fn title_reflects_actual_remaining_time_when_entering_mid_window() {
        let settings = AppSettings::default();
        let now = Utc::now();
        let mut tracker = HashMap::new();

        // 14h 10m left -> milestone 24 for scheduling, but title should say "14h Left", NOT "1 Day"
        let providers = vec![make_provider(
            "antigravity",
            "Antigravity",
            "gemini-weekly",
            "weekly",
            0.85,
            Some((now + ChronoDuration::hours(14) + ChronoDuration::minutes(10)).to_rfc3339()),
        )];
        let (due, _) = evaluate_reset_reminders(&providers, &settings, now, &mut tracker);
        assert_eq!(due.len(), 1);
        assert_eq!(due[0].milestone_hour, 24);
        let (title, body, _) = build_reset_reminder_notification(&due, now).unwrap();
        assert!(title.starts_with("14h Left Before Reset"), "got title: {}", title);
        assert!(body.contains("14h 10m"), "got body: {}", body);

        // 12h 20m left (milestone 24) must NOT claim "12 Hours Before Reset" before entering <=12h
        let mut tracker2 = HashMap::new();
        let providers2 = vec![make_provider(
            "antigravity",
            "Antigravity",
            "gemini-weekly",
            "weekly",
            0.85,
            Some((now + ChronoDuration::hours(12) + ChronoDuration::minutes(20)).to_rfc3339()),
        )];
        let (due2, _) = evaluate_reset_reminders(&providers2, &settings, now, &mut tracker2);
        assert_eq!(due2[0].milestone_hour, 24);
        let (title2, _, _) = build_reset_reminder_notification(&due2, now).unwrap();
        assert!(
            title2.starts_with("13h Left Before Reset"),
            "got title: {}",
            title2
        );
    }

    #[test]
    fn tray_tooltip_respects_windows_127_utf16_limit() {
        let settings = AppSettings::default();
        let now = Utc::now();
        let providers = vec![
            make_provider(
                "antigravity",
                "Antigravity",
                "gemini-weekly",
                "weekly",
                0.92,
                Some((now + ChronoDuration::hours(23) + ChronoDuration::minutes(15)).to_rfc3339()),
            ),
            make_provider(
                "codex",
                "OpenAI Codex",
                "codex-weekly",
                "weekly",
                0.55,
                Some((now + ChronoDuration::hours(11) + ChronoDuration::minutes(45)).to_rfc3339()),
            ),
            make_provider(
                "claude",
                "Claude Code",
                "claude-weekly",
                "weekly",
                0.44,
                Some((now + ChronoDuration::hours(2) + ChronoDuration::minutes(30)).to_rfc3339()),
            ),
        ];
        let expiring = collect_expiring_quotas(&providers, &settings, now);
        let (_, _, tooltip) = find_tray_metric(&providers, "lowest_all", &expiring, true);
        assert!(
            tooltip.encode_utf16().count() <= 127,
            "Tooltip exceeded Windows 127 UTF-16 limit ({}): {}",
            tooltip.encode_utf16().count(),
            tooltip
        );
        assert!(tooltip.contains("Reset Soon:"));

        // When reset_watch_active is false (e.g. master notifications off), Reset Soon is omitted
        let (_, _, tooltip_off) = find_tray_metric(&providers, "lowest_all", &expiring, false);
        assert!(!tooltip_off.contains("Reset Soon:"));
    }

    #[test]
    fn manual_ai_credits_trigger_24h_and_hourly_reset_reminders() {
        let settings = AppSettings::default();
        let now = Utc::now();
        let mut tracker = HashMap::new();

        let google_flow = ManualService {
            id: "flow-1".to_string(),
            name: "Google Flow".to_string(),
            subtitle: "Veo Video Credits".to_string(),
            icon_key: "film".to_string(),
            accent_color: "#38bdf8".to_string(),
            unit: "credits".to_string(),
            display_mode: "remaining".to_string(),
            current_value: 680.0,
            max_value: 1000.0,
            reset_label: Some("Monthly credits".to_string()),
            reset_at: Some((now + ChronoDuration::hours(8)).to_rfc3339()),
            remind_before_reset: true,
            reminder_lead_hours: 72,
            dashboard_url: Some("https://labs.google/fx/tools/flow".to_string()),
            stale_checkin_days: None,
            auto_renew_prompt: true,
            spent_this_month: 0.0,
            spent_month_key: None,
            notes: String::new(),
            alert_below_pct: Some(15),
            updated_at: now.to_rfc3339(),
        };
        let higgsfield = ManualService {
            id: "higgs-1".to_string(),
            name: "Higgsfield AI".to_string(),
            subtitle: "Cinema Credits".to_string(),
            icon_key: "clapperboard".to_string(),
            accent_color: "#f43f5e".to_string(),
            unit: "credits".to_string(),
            display_mode: "remaining".to_string(),
            current_value: 450.0,
            max_value: 600.0,
            reset_label: Some("Monthly credits".to_string()),
            reset_at: Some((now + ChronoDuration::hours(22)).to_rfc3339()),
            remind_before_reset: true,
            reminder_lead_hours: 72,
            dashboard_url: Some("https://higgsfield.ai".to_string()),
            stale_checkin_days: None,
            auto_renew_prompt: true,
            spent_this_month: 0.0,
            spent_month_key: None,
            notes: String::new(),
            alert_below_pct: Some(15),
            updated_at: now.to_rfc3339(),
        };
        let muted_pool = ManualService {
            id: "muted-1".to_string(),
            remind_before_reset: false,
            ..google_flow.clone()
        };

        let manuals = vec![google_flow, higgsfield, muted_pool];
        let (due, mutated) =
            evaluate_all_reset_reminders(&[], &manuals, &settings, now, &mut tracker);

        assert!(mutated);
        assert_eq!(due.len(), 2);
        assert_eq!(due[0].provider_name, "Google Flow");
        assert_eq!(due[0].milestone_hour, 8);
        assert_eq!(due[0].remaining_pct, 68);
        assert_eq!(due[1].provider_name, "Higgsfield AI");
        assert_eq!(due[1].milestone_hour, 24);
        assert_eq!(due[1].remaining_pct, 75);
    }

    #[test]
    fn lowest_all_excludes_synthetic_prepaid_balance_buckets() {
        let now = Utc::now();
        let coding = make_provider(
            "antigravity",
            "Antigravity",
            "gemini-5h",
            "5h",
            0.90,
            Some((now + ChronoDuration::hours(3)).to_rfc3339()),
        );
        let deepseek_prepaid = make_provider(
            "deepseek-api",
            "DeepSeek API",
            "deepseek-balance",
            "prepaid",
            0.15,
            None,
        );
        let providers = vec![coding, deepseek_prepaid];
        // `lowest_all` ignores synthetic prepaid scale and reports 90%
        let (frac_all, _, _) = find_tray_metric(&providers, "lowest_all", &[], false);
        assert!((frac_all.unwrap() - 0.90).abs() < 0.001);

        // Explicitly choosing `deepseek-balance` still surfaces its balance ratio
        let (frac_ds, _, _) = find_tray_metric(&providers, "deepseek-balance", &[], false);
        assert!((frac_ds.unwrap() - 0.15).abs() < 0.001);
    }

    #[test]
    fn seventy_two_hour_lead_fires_3d_and_2d_milestones() {
        assert_eq!(compute_reset_milestone_hour_with_lead(70 * 3_600, 72), Some(72));
        assert_eq!(compute_reset_milestone_hour_with_lead(40 * 3_600, 72), Some(48));
        assert_eq!(compute_reset_milestone_hour_with_lead(70 * 3_600, 24), None);
    }
}
