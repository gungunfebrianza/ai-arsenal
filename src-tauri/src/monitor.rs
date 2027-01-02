use std::collections::{HashMap, HashSet};
use std::fs;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex as StdMutex, OnceLock};
use std::time::{Duration, Instant, SystemTime};

use chrono::{DateTime, Datelike, Local, Timelike, Utc};
use notify::event::ModifyKind;
use notify::{Event, EventKind, RecursiveMode, Watcher};
use tauri::menu::{CheckMenuItem, MenuItem};
use tauri::{AppHandle, Emitter, Manager, Wry};
use tauri_plugin_autostart::ManagerExt;
use tauri_plugin_notification::NotificationExt;
use tokio::sync::{mpsc, Mutex, Notify};
use tokio::task::JoinSet;

use crate::models::{
    default_provider_catalog, AppSettings, BurnRateStats, CachedSnapshotFile, CliDiagnostic,
    DashboardPayload, ExpiringQuotaInfo, HistorySample, ManualService, ProviderSnapshot,
    QuotaBucket, ResetReminderState,
};
use crate::providers::balances::{
    apply_balance_peak, fetch_optional_api_balances, fetch_single_api_balance,
    BALANCE_MIN_POLL_SECS, LIVE_DEEPSEEK_KEY_ID, LIVE_OPENROUTER_KEY_ID,
};
use crate::providers::claude::{
    is_bridge_installed, telemetry_file_path, upgrade_bridge_plugin_if_outdated, TELEMETRY_FILENAME,
};
use crate::providers::codex::shutdown_codex_client;
use crate::providers::manual_sync::{
    delete_api_key, fetch_manual_api_balance, has_api_key, load_api_key, missing_key_message, store_api_key,
    ApiBalanceReading,
};
use crate::providers::{build_live_providers, collect_cli_diagnostics, UsageProvider};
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
    icon_key: Option<(Option<u32>, bool, bool, u32, u32)>,
    #[cfg(any(target_os = "macos", target_os = "linux"))]
    title: Option<String>,
    tooltip: Option<String>,
    summary_text: Option<String>,
    reset_text: Option<String>,
    notifications_checked: Option<bool>,
    sound_checked: Option<bool>,
    reset_reminders_checked: Option<bool>,
    snooze_checked: Option<bool>,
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
    pub snooze_item: Option<CheckMenuItem<Wry>>,
}

#[derive(Clone)]
pub struct ImportUndo {
    pub settings: AppSettings,
    pub services: Vec<ManualService>,
    /// Settings and Vault as imported, to detect later edits that an undo would discard
    pub imported_settings: AppSettings,
    pub imported_services: Vec<ManualService>,
}

#[derive(Debug, Clone, Copy)]
pub struct ProviderFailure {
    pub count: u32,
    pub last_at: Instant,
}

pub struct SharedInner {
    pub storage: AppStorage,
    pub revision: u64,
    pub providers: Vec<ProviderSnapshot>,
    pub manual_services: Vec<ManualService>,
    pub history: Vec<HistorySample>,
    pub last_cleared_history: Option<Vec<HistorySample>>,
    /// State from before the last backup import, for its Undo button
    pub import_undo: Option<ImportUndo>,
    /// Data-loading problems to show in the UI until dismissed
    pub notices: Vec<String>,
    pub balance_peaks: HashMap<String, f64>,
    /// Consecutive failures per live provider, for background retry backoff
    pub provider_failures: HashMap<String, ProviderFailure>,
    pub cached_burn_rates: Vec<BurnRateStats>,
    pub cli_diagnostics: Vec<CliDiagnostic>,
    pub settings: AppSettings,
    pub last_poll_at: Option<String>,
    /// Tracks the last background API balance poll so rapid CLI ticks obey BALANCE_MIN_POLL_SECS (EXT-031).
    pub last_balance_poll_at: Option<Instant>,
    pub autostart_enabled_cache: Option<bool>,
    pub claude_bridge_installed_cache: bool,
    pub has_deepseek_api_key_cache: bool,
    pub has_openrouter_api_key_cache: bool,
    /// Tracks alert state per bucket_id (or manual service id): 0 = ok, 1 = warn, 2 = critical
    pub alert_levels_sent: HashMap<String, u8>,
    /// The non-zero alert levels last written to disk
    alert_levels_saved: HashMap<String, u8>,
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
    /// Single-flight lock prevents overlapping full polls
    pub poll_lock: Mutex<()>,
    /// One lock per live provider, so refreshing one never waits for a slow neighbour and
    /// the same CLI is never run twice at once
    provider_locks: HashMap<&'static str, Mutex<()>>,
    /// Serializes history, alert and snapshot commits so they reach disk in order
    pub commit_lock: Mutex<()>,
    /// Keeps alert-level saves in order
    alert_save_lock: Mutex<()>,
    /// Suppresses focus-loss auto-hide while a native OS file picker dialog is open
    pub dialog_open: AtomicBool,
    /// Tracks whether the flyout WebView is currently visible so background polls skip
    /// IPC serialization & renderer wakeups while hidden in the tray.
    pub window_visible: AtomicBool,
    /// Marks that state changed while hidden and should flush once immediately on reveal.
    pub pending_ui_sync: AtomicBool,
    /// Monotonic token to cancel pending idle WebView2 suspend timers if reopened quickly.
    pub suspend_gen: AtomicU64,
}

impl AppState {
    /// Constructs state purely from local storage files (no OS Keychain, D-Bus, PATH, or
    /// home-directory probes). Keeps startup non-blocking (EXT-041) and tests hermetic (EXT-048).
    pub fn new(storage: AppStorage) -> Self {
        let (settings, settings_notice) = storage.load_settings();
        let has_deepseek_api_key_cache = settings.deepseek_api_key.is_some();
        let has_openrouter_api_key_cache = settings.openrouter_api_key.is_some();

        let (manual_services, vault_notice) = storage.load_manual_services();
        let balance_peaks = storage.load_balance_peaks();
        let history = storage.load_history();
        let cached_burn_rates = compute_burn_rates(&history);
        let reset_reminders_sent = storage.load_reset_reminder_state();
        let stale_checkins_sent = storage.load_stale_checkins();
        let alert_levels_sent = storage.load_alert_levels();
        let cached_snap = storage.load_last_snapshot();
        let (initial_providers, initial_poll_at) = match cached_snap {
            Some(c) => (order_and_filter_providers(c.providers, &settings), c.last_poll_at),
            None => (Vec::new(), None),
        };
        Self {
            inner: Mutex::new(SharedInner {
                storage,
                revision: 1,
                providers: initial_providers,
                manual_services,
                history,
                last_cleared_history: None,
                import_undo: None,
                notices: [settings_notice, vault_notice].into_iter().flatten().collect(),
                balance_peaks,
                provider_failures: HashMap::new(),
                cached_burn_rates,
                cli_diagnostics: Vec::new(),
                settings,
                last_poll_at: initial_poll_at,
                last_balance_poll_at: None,
                autostart_enabled_cache: None,
                claude_bridge_installed_cache: false,
                has_deepseek_api_key_cache,
                has_openrouter_api_key_cache,
                alert_levels_sent: alert_levels_sent.clone(),
                alert_levels_saved: alert_levels_sent,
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
            provider_locks: build_live_providers()
                .iter()
                .map(|p| (p.id(), Mutex::new(())))
                .collect(),
            commit_lock: Mutex::new(()),
            alert_save_lock: Mutex::new(()),
            dialog_open: AtomicBool::new(false),
            window_visible: AtomicBool::new(false),
            pending_ui_sync: AtomicBool::new(false),
            suspend_gen: AtomicU64::new(0),
        }
    }

    /// Runs blocking OS probes (legacy API key migration, Keychain/D-Bus presence,
    /// managed Claude bridge upgrade, and CLI PATH diagnostics) off the main thread
    /// after tray setup completes (EXT-041).
    pub async fn hydrate_startup_probes(app: AppHandle) {
        let state = app.state::<AppState>();
        let (storage, mut settings_copy) = {
            let guard = state.inner.lock().await;
            (guard.storage.clone(), guard.settings.clone())
        };

        let result = tokio::task::spawn_blocking(move || {
            upgrade_bridge_plugin_if_outdated();

            let mut migrated = false;
            if let Some(raw_ds) = settings_copy.deepseek_api_key.take() {
                let trimmed = raw_ds.trim();
                if !trimmed.is_empty() {
                    if store_api_key(LIVE_DEEPSEEK_KEY_ID, trimmed).is_ok() {
                        migrated = true;
                    } else {
                        settings_copy.deepseek_api_key = Some(raw_ds);
                    }
                } else {
                    migrated = true;
                }
            }
            if let Some(raw_or) = settings_copy.openrouter_api_key.take() {
                let trimmed = raw_or.trim();
                if !trimmed.is_empty() {
                    if store_api_key(LIVE_OPENROUTER_KEY_ID, trimmed).is_ok() {
                        migrated = true;
                    } else {
                        settings_copy.openrouter_api_key = Some(raw_or);
                    }
                } else {
                    migrated = true;
                }
            }
            let has_ds = has_api_key(LIVE_DEEPSEEK_KEY_ID) || settings_copy.deepseek_api_key.is_some();
            let has_or =
                has_api_key(LIVE_OPENROUTER_KEY_ID) || settings_copy.openrouter_api_key.is_some();
            let diags = collect_cli_diagnostics(&settings_copy);
            let bridge_installed = is_bridge_installed();
            (
                migrated,
                settings_copy.deepseek_api_key,
                settings_copy.openrouter_api_key,
                has_ds,
                has_or,
                diags,
                bridge_installed,
            )
        })
        .await;

        let Ok((migrated, ds_legacy, or_legacy, has_ds, has_or, diags, bridge_installed)) = result
        else {
            return;
        };

        if migrated {
            let _write_guard = state.write_lock.lock().await;
            let next_settings = {
                let mut guard = state.inner.lock().await;
                guard.settings.deepseek_api_key = ds_legacy;
                guard.settings.openrouter_api_key = or_legacy;
                guard.settings.clone()
            };
            if let Err(err) = storage.save_settings_async(next_settings).await {
                crate::logging::log_err("startup", "save migrated settings", err);
            }
        }

        {
            let mut guard = state.inner.lock().await;
            guard.has_deepseek_api_key_cache = has_ds;
            guard.has_openrouter_api_key_cache = has_or;
            guard.cli_diagnostics = diags;
            guard.claude_bridge_installed_cache = bridge_installed;
            guard.revision = guard.revision.wrapping_add(1);
        }

        if state.window_visible.load(Ordering::Acquire) {
            state.pending_ui_sync.store(false, Ordering::Release);
            let payload = state.build_payload(&app).await;
            let _ = app.emit(EVENT_STATE_UPDATED, &payload);
        } else {
            state.pending_ui_sync.store(true, Ordering::Release);
        }
    }

    /// Saves sent low-quota alerts if they changed since the last save.
    pub async fn persist_alert_levels(&self) {
        let _save_guard = self.alert_save_lock.lock().await;
        let (storage, levels) = {
            let guard = self.inner.lock().await;
            let levels: HashMap<String, u8> = guard
                .alert_levels_sent
                .iter()
                .filter(|(_, level)| **level > 0)
                .map(|(id, level)| (id.clone(), *level))
                .collect();
            if levels == guard.alert_levels_saved {
                return;
            }
            (guard.storage.clone(), levels)
        };
        match storage.save_alert_levels_async(levels.clone()).await {
            Ok(()) => self.inner.lock().await.alert_levels_saved = levels,
            Err(err) => crate::logging::log_err("alerts", "save alert levels", err),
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
        let mut providers = order_and_filter_providers(guard.providers.clone(), &guard.settings);
        for p in &mut providers {
            for g in &mut p.groups {
                for b in &mut g.buckets {
                    b.is_long_window = QuotaBucket::classify_long_window(&b.window, &b.name);
                }
            }
        }
        let expiring_quotas = collect_all_expiring_quotas(
            &providers,
            &guard.manual_services,
            &guard.settings,
            Utc::now(),
        );
        let notification_permission = app
            .notification()
            .permission_state()
            .ok()
            .map(|p| format!("{:?}", p).to_lowercase());
        DashboardPayload {
            revision: guard.revision,
            providers,
            manual_services: guard
                .manual_services
                .iter()
                .map(with_current_month_spend)
                .collect(),
            burn_rates: guard.cached_burn_rates.clone(),
            expiring_quotas,
            cli_diagnostics: guard.cli_diagnostics.clone(),
            settings: AppSettings {
                // Legacy plaintext keys stay in the backend
                deepseek_api_key: None,
                openrouter_api_key: None,
                ..guard.settings.clone()
            },
            autostart_enabled,
            claude_bridge_installed: guard.claude_bridge_installed_cache,
            supports_windows_acrylic: crate::is_windows11_or_newer(),
            uses_24h_clock: crate::desktop_uses_24h_clock(),
            has_deepseek_api_key: guard.has_deepseek_api_key_cache,
            has_openrouter_api_key: guard.has_openrouter_api_key_cache,
            notices: guard.notices.clone(),
            provider_catalog: default_provider_catalog(),
            notification_permission,
            last_poll_at: guard.last_poll_at.clone(),
        }
    }
}

pub fn order_and_filter_providers(
    providers: Vec<ProviderSnapshot>,
    settings: &AppSettings,
) -> Vec<ProviderSnapshot> {
    let mut visible: Vec<ProviderSnapshot> = providers
        .into_iter()
        .filter(|p| !settings.hidden_providers.iter().any(|h| h == &p.id))
        .collect();
    visible.sort_by_key(|p| {
        settings
            .provider_order
            .iter()
            .position(|id| id == &p.id)
            .unwrap_or(usize::MAX)
    });
    visible
}

pub fn is_snoozed(settings: &AppSettings, now: DateTime<Utc>) -> bool {
    settings
        .snooze_until
        .as_deref()
        .and_then(|s| DateTime::parse_from_rfc3339(s).ok())
        .map(|dt| dt.with_timezone(&Utc) > now)
        .unwrap_or(false)
}

pub fn is_in_quiet_hours(settings: &AppSettings, now_utc: DateTime<Utc>) -> bool {
    if !settings.quiet_hours_enabled {
        return false;
    }
    let start = settings.quiet_hours_start % 24;
    let end = settings.quiet_hours_end % 24;
    if start == end {
        return false;
    }
    let local_hour = now_utc.with_timezone(&Local).hour() as u8;
    if start < end {
        local_hour >= start && local_hour < end
    } else {
        local_hour >= start || local_hour < end
    }
}

pub fn is_alert_silenced(settings: &AppSettings, now_utc: DateTime<Utc>) -> bool {
    !settings.notifications_enabled
        || is_snoozed(settings, now_utc)
        || is_in_quiet_hours(settings, now_utc)
}

pub fn current_month_key() -> String {
    Local::now().format("%Y-%m").to_string()
}

/// Adds to this month's spend, starting over when the calendar month changed.
fn add_monthly_spend(svc: &mut ManualService, amount: f64) {
    let month_key = current_month_key();
    if svc.spent_month_key.as_deref() != Some(month_key.as_str()) {
        svc.spent_this_month = 0.0;
        svc.spent_month_key = Some(month_key);
    }
    if amount > 0.0 && amount.is_finite() {
        svc.spent_this_month = ((svc.spent_this_month + amount) * 100.0).round() / 100.0;
    }
}

pub fn accumulate_monthly_spend(svc: &mut ManualService, prev_val: f64, next_val: f64) {
    let spent = if svc.display_mode == "used" {
        next_val - prev_val
    } else {
        prev_val - next_val
    };
    add_monthly_spend(svc, spent);
}

/// A copy for display, with spend from a previous calendar month shown as zero.
fn with_current_month_spend(svc: &ManualService) -> ManualService {
    let mut shown = svc.clone();
    if shown.spent_month_key.as_deref() != Some(current_month_key().as_str()) {
        shown.spent_this_month = 0.0;
    }
    shown
}

/// Writes a synced API balance into a card and counts any drop since the last sync as spend.
/// Returns `true` when user-visible card data changed (value, max, currency, spend, first sync,
/// or clearing a prior error); returns `false` when only the sync timestamp advanced (EXT-036).
fn apply_balance_reading(svc: &mut ManualService, reading: &ApiBalanceReading, now: String) -> bool {
    let prev_value = svc.current_value;
    let prev_max = svc.max_value;
    let prev_currency = svc.currency.clone();
    let prev_spend = svc.spent_this_month;
    let prev_error = svc.last_sync_error.clone();
    let was_first_sync = svc.last_synced_at.is_none();

    let is_used_mode = svc.display_mode == "used";
    let prev_remaining = if is_used_mode {
        svc.max_value - svc.current_value
    } else {
        svc.current_value
    };

    if svc.currency != reading.currency {
        // Amounts in different currencies can't be compared or added up
        svc.currency = reading.currency.clone();
        svc.max_value = reading.remaining.max(1.0);
        svc.spent_this_month = 0.0;
        svc.last_synced_at = None;
    }
    svc.max_value = svc
        .max_value
        .max(reading.total.unwrap_or(0.0))
        .max(reading.remaining)
        .max(1.0);
    svc.current_value = if is_used_mode {
        (svc.max_value - reading.remaining).clamp(0.0, svc.max_value)
    } else {
        reading.remaining.clamp(0.0, svc.max_value)
    };
    // Before the first sync the old value was only the user's estimate
    let spent = if svc.last_synced_at.is_some() {
        prev_remaining - reading.remaining
    } else {
        0.0
    };
    add_monthly_spend(svc, spent);
    svc.last_sync_error = None;
    svc.last_synced_at = Some(now.clone());

    let material_change = was_first_sync
        || (svc.current_value - prev_value).abs() >= 0.005
        || (svc.max_value - prev_max).abs() >= 0.005
        || svc.currency != prev_currency
        || (svc.spent_this_month - prev_spend).abs() >= 0.005
        || prev_error.is_some();
    if material_change {
        svc.updated_at = now;
    }
    material_change
}

fn days_in_month(year: i32, month: u32) -> u32 {
    let (next_year, next_month) = if month == 12 { (year + 1, 1) } else { (year, month + 1) };
    chrono::NaiveDate::from_ymd_opt(next_year, next_month, 1)
        .and_then(|d| d.pred_opt())
        .map(|d| d.day())
        .unwrap_or(28)
}

/// Local day of month a reset date falls on.
pub fn local_reset_day(iso: Option<&str>) -> Option<u32> {
    let dt = DateTime::parse_from_rfc3339(iso?).ok()?;
    Some(dt.with_timezone(&Local).day())
}

/// Moves a reset forward by one cycle, keeping the local clock time. Monthly resets return
/// to `anchor_day` whenever the month is long enough for it.
fn next_reset_step(
    current: DateTime<Utc>,
    cadence: &str,
    anchor_day: Option<u32>,
) -> Option<DateTime<Utc>> {
    let local = current.with_timezone(&Local);
    let date = match cadence {
        "daily" => local.date_naive() + chrono::Duration::days(1),
        "weekly" => local.date_naive() + chrono::Duration::days(7),
        "monthly" => {
            let (year, month) = if local.month() == 12 {
                (local.year() + 1, 1)
            } else {
                (local.year(), local.month() + 1)
            };
            let day = anchor_day
                .unwrap_or(local.day())
                .clamp(1, days_in_month(year, month));
            chrono::NaiveDate::from_ymd_opt(year, month, day)?
        }
        _ => return None,
    };
    let naive = date.and_time(local.time());
    naive
        .and_local_timezone(Local)
        .earliest()
        // The clock time is skipped by a DST change that day
        .or_else(|| {
            (naive + chrono::Duration::hours(1))
                .and_local_timezone(Local)
                .earliest()
        })
        .map(|dt| dt.with_timezone(&Utc))
}

fn advance_reset_timestamp(
    current: DateTime<Utc>,
    cadence: &str,
    anchor_day: Option<u32>,
    now: DateTime<Utc>,
) -> DateTime<Utc> {
    let mut next = current;
    let mut safety = 0;
    while next <= now && safety < 4_000 {
        let Some(stepped) = next_reset_step(next, cadence, anchor_day) else {
            break;
        };
        next = stepped;
        safety += 1;
    }
    next
}

/// Refills a card and rolls its reset date forward by one cycle (monthly if it has no
/// cadence), then past any cycles that were missed.
pub fn renew_service(svc: &mut ManualService, now: DateTime<Utc>) {
    svc.current_value = if svc.display_mode == "used" {
        0.0
    } else {
        svc.max_value
    };
    svc.updated_at = now.to_rfc3339();
    let reset = svc.reset_at.clone().or_else(|| svc.next_reset_at.clone());
    let Some(current) = reset
        .as_deref()
        .and_then(|s| DateTime::parse_from_rfc3339(s).ok())
        .map(|dt| dt.with_timezone(&Utc))
    else {
        return;
    };
    let cadence = svc.reset_cadence.clone().unwrap_or_else(|| "monthly".to_string());
    if svc.reset_anchor_day.is_none() {
        svc.reset_anchor_day = local_reset_day(reset.as_deref());
    }
    if let Some(first) = next_reset_step(current, &cadence, svc.reset_anchor_day) {
        let next = advance_reset_timestamp(first, &cadence, svc.reset_anchor_day, now).to_rfc3339();
        svc.reset_at = Some(next.clone());
        svc.next_reset_at = Some(next);
    }
}

pub fn process_manual_service_resets(services: &mut [ManualService], now: DateTime<Utc>) -> bool {
    let mut changed = false;
    let now_str = now.to_rfc3339();
    for svc in services.iter_mut() {
        if !svc.auto_reset_enabled {
            continue;
        }
        let Some(next_str) = svc.next_reset_at.as_deref().or(svc.reset_at.as_deref()) else {
            continue;
        };
        let Ok(next_dt) = DateTime::parse_from_rfc3339(next_str) else {
            continue;
        };
        let next_utc = next_dt.with_timezone(&Utc);
        if next_utc <= now {
            svc.current_value = if svc.display_mode == "used" {
                0.0
            } else {
                svc.max_value
            };
            svc.updated_at = now_str.clone();
            if let Some(ref cadence) = svc.reset_cadence {
                if svc.reset_anchor_day.is_none() {
                    svc.reset_anchor_day = Some(next_utc.with_timezone(&Local).day());
                }
                let advanced =
                    advance_reset_timestamp(next_utc, cadence, svc.reset_anchor_day, now)
                        .to_rfc3339();
                svc.next_reset_at = Some(advanced.clone());
                svc.reset_at = Some(advanced);
            } else {
                svc.next_reset_at = None;
                svc.reset_at = None;
            }
            changed = true;
        }
    }
    changed
}

/// Returns `true` for long-cycle quota buckets (weekly, monthly, daily >= 24h)
/// that qualify for unused-quota reset reminders (24h–72h lead, then 12h & hourly).
/// Excludes short rolling windows like 5-hour limits so users aren't spammed hourly 24/7.
pub fn is_long_reset_window(bucket: &QuotaBucket) -> bool {
    QuotaBucket::classify_long_window(&bucket.window, &bucket.name)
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
        "usd" => match svc.currency.as_deref() {
            None => format!("${:.2} left", remaining_val),
            Some("CNY") => format!("¥{:.2} left", remaining_val),
            Some(code) => format!("{:.2} {} left", remaining_val, code),
        },
        "credits" => format!("{} cr left", remaining_val.round() as i64),
        "requests" => format!("{} req left", remaining_val.round() as i64),
        _ => format!("{:.0}% left", remaining_val),
    }
}

fn is_provider_muted(settings: &AppSettings, provider_id: &str) -> bool {
    settings.muted_providers.iter().any(|id| id == provider_id)
}

/// Whether reminders are muted for this one reset. The next cycle reminds again.
fn is_cycle_muted(settings: &AppSettings, bucket_id: &str, reset: DateTime<Utc>) -> bool {
    settings
        .muted_reset_cycles
        .get(bucket_id)
        .is_some_and(|epoch| (epoch - reset.timestamp()).abs() <= RESET_CYCLE_TOLERANCE_SECS)
}

/// Collects all live coding-agent buckets AND manual AI credit/balance services
/// that still have unused quota/credits within their configured lead window (24h–72h).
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
                if !bucket.has_fresh_reading() || !is_long_reset_window(bucket) {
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
                    reset_time: reset_str.to_string(),
                    secs_until_reset: secs_left,
                    milestone_hour,
                    muted: is_provider_muted(settings, &provider.id)
                        || is_cycle_muted(settings, &bucket.id, reset_dt.with_timezone(&Utc)),
                });
            }
        }
    }

    for svc in manual_services {
        if !svc.remind_before_reset {
            continue;
        }
        let Some(ref reset_str) = svc.reset_at.as_ref().or(svc.next_reset_at.as_ref()) else {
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
            reset_time: reset_str.to_string(),
            secs_until_reset: secs_left,
            milestone_hour,
            muted: is_cycle_muted(
                settings,
                &format!("manual:{}", svc.id),
                reset_dt.with_timezone(&Utc),
            ),
        });
    }

    items.sort_by_key(|item| item.secs_until_reset);
    items
}

/// Collects all coding-agent buckets that still have unused quota within 24 hours of reset.
#[cfg(test)]
pub fn collect_expiring_quotas(
    providers: &[ProviderSnapshot],
    settings: &AppSettings,
    now: DateTime<Utc>,
) -> Vec<ExpiringQuotaInfo> {
    collect_all_expiring_quotas(providers, &[], settings, now)
}

/// Evaluates which unused-quota reset reminders are due for a pre-collected list of items
/// and updates the persisted deduplication tracker.
pub fn evaluate_reset_reminders_for_items(
    expiring: Vec<ExpiringQuotaInfo>,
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

    let mut due = Vec::new();
    for item in expiring.into_iter().filter(|item| !item.muted) {
        let Ok(reset_dt) = DateTime::parse_from_rfc3339(&item.reset_time) else {
            continue;
        };
        let reset_epoch = reset_dt.with_timezone(&Utc).timestamp();

        let should_fire = match tracker.get(&item.bucket_id) {
            Some(prev)
                if (reset_epoch - prev.reset_epoch_secs).abs() <= RESET_CYCLE_TOLERANCE_SECS =>
            {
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

/// Evaluates which unused-quota reset reminders (live + manual AI tools) are due on this
/// poll cycle and updates the persisted deduplication tracker.
pub fn evaluate_all_reset_reminders(
    providers: &[ProviderSnapshot],
    manual_services: &[ManualService],
    settings: &AppSettings,
    now: DateTime<Utc>,
    tracker: &mut HashMap<String, ResetReminderState>,
) -> (Vec<ExpiringQuotaInfo>, bool) {
    let expiring = collect_all_expiring_quotas(providers, manual_services, settings, now);
    evaluate_reset_reminders_for_items(expiring, settings, now, tracker)
}

#[cfg(test)]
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
        "deepseek-api" => "DeepSeek".to_string(),
        "openrouter-api" => "OpenRouter".to_string(),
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

/// Current usage-limit readings that say how much of a provider is left to use.
///
/// A provider can have separate pools, such as Antigravity's Gemini and partner
/// models. A used-up pool is left out while another one still works; otherwise it
/// would hold the whole provider at 0% until its weekly reset.
fn usable_limits(provider: &ProviderSnapshot) -> Vec<&QuotaBucket> {
    let pools: Vec<Vec<&QuotaBucket>> = provider
        .groups
        .iter()
        .map(|g| {
            g.buckets
                .iter()
                // A prepaid balance has no limit window, and stale readings stay off the tray
                .filter(|b| b.has_fresh_reading() && b.window != "prepaid")
                .collect::<Vec<_>>()
        })
        .filter(|pool| !pool.is_empty())
        .collect();
    let is_used_up = |pool: &[&QuotaBucket]| pool.iter().any(|b| b.remaining_fraction < 0.005);
    let any_usable = pools.iter().any(|pool| !is_used_up(pool));
    pools
        .into_iter()
        .filter(|pool| !any_usable || !is_used_up(pool))
        .flatten()
        .collect()
}

fn lowest_bucket_in(providers: &[ProviderSnapshot], provider_filter: Option<&str>) -> Option<f64> {
    let min = providers
        .iter()
        .filter(|p| p.status == "ok")
        .filter(|p| provider_filter.map(|f| p.id == f).unwrap_or(true))
        .flat_map(usable_limits)
        .map(|b| b.remaining_fraction)
        .fold(f64::INFINITY, f64::min);

    if min.is_finite() {
        Some(min)
    } else {
        None
    }
}

/// Whether a provider only reports a money balance, not a usage limit.
fn provider_is_prepaid(provider: &ProviderSnapshot) -> bool {
    let mut buckets = provider.groups.iter().flat_map(|g| g.buckets.iter()).peekable();
    buckets.peek().is_some() && buckets.all(|b| b.window == "prepaid")
}

fn summarize_providers(providers: &[ProviderSnapshot]) -> String {
    let mut parts = Vec::new();
    for provider in providers {
        if provider.status != "ok" {
            continue;
        }
        let short_name = short_provider_name(&provider.id, &provider.name);

        let min_p = usable_limits(provider)
            .into_iter()
            .map(|b| b.remaining_fraction)
            .fold(f64::INFINITY, f64::min);

        if provider_is_prepaid(provider) {
            if let Some(ref amount) = provider.badge {
                parts.push(format!("{}: {}", short_name, amount));
            }
        } else if min_p.is_finite() {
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

    let selected_fraction = if metric == "lowest_all" {
        lowest_bucket_in(providers, None)
    } else if let Some(pid) = metric.strip_prefix("lowest_") {
        lowest_bucket_in(providers, Some(pid)).or_else(|| {
            // Support prepaid API-balance providers explicitly chosen via `lowest_<id>` (EXT-007)
            let min = providers
                .iter()
                .filter(|p| p.status == "ok" && p.id == pid)
                .flat_map(|p| p.groups.iter())
                .flat_map(|g| g.buckets.iter())
                .filter(|b| b.has_fresh_reading())
                .map(|b| b.remaining_fraction)
                .fold(f64::INFINITY, f64::min);
            min.is_finite().then_some(min)
        })
    } else {
        all_buckets
            .iter()
            .find(|b| b.id == metric && !b.unknown && !b.stale)
            .map(|b| b.remaining_fraction)
            .or_else(|| lowest_bucket_in(providers, None))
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

fn build_menu_bar_title(
    providers: &[ProviderSnapshot],
    fraction: Option<f64>,
    is_error: bool,
    mode: &str,
) -> String {
    match mode {
        "lowest_pct" => {
            if is_error {
                "!".to_string()
            } else if let Some(f) = fraction {
                format!("{}%", (f.clamp(0.0, 1.0) * 100.0).round() as u32)
            } else {
                String::new()
            }
        }
        "multi_summary" => {
            let mut parts = Vec::new();
            for p in providers {
                if p.status != "ok" {
                    continue;
                }
                let min_p = usable_limits(p)
                    .into_iter()
                    .map(|b| b.remaining_fraction)
                    .fold(f64::INFINITY, f64::min);
                if min_p.is_finite() {
                    let prefix = match p.id.as_str() {
                        "antigravity" => "A".to_string(),
                        "codex" => "C".to_string(),
                        "claude" => "L".to_string(),
                        _ => p
                            .name
                            .chars()
                            .next()
                            .map(|c| c.to_uppercase().to_string())
                            .unwrap_or_else(|| "?".to_string()),
                    };
                    parts.push(format!("{}:{}", prefix, (min_p * 100.0).round() as u32));
                }
            }
            parts.join(" ")
        }
        _ => String::new(),
    }
}

pub fn update_tray_appearance(
    app: &AppHandle,
    providers: &[ProviderSnapshot],
    manual_services: &[ManualService],
    settings: &AppSettings,
    handles: &TrayMenuHandles,
) {
    let now_utc = Utc::now();
    let visible_providers = order_and_filter_providers(providers.to_vec(), settings);
    let reset_watch_active = settings.notifications_enabled && settings.reset_reminders_enabled;
    let mut expiring =
        collect_all_expiring_quotas(&visible_providers, manual_services, settings, now_utc);
    expiring.retain(|item| !item.muted);
    let has_reset_alert = reset_watch_active && !expiring.is_empty();
    let (fraction, is_error, tooltip) = find_tray_metric(
        &visible_providers,
        &settings.tray_metric,
        &expiring,
        reset_watch_active,
    );

    let icon_key = (
        fraction.map(|f| (f.clamp(0.0, 1.0) * 100.0).round() as u32),
        is_error,
        has_reset_alert,
        settings.warn_threshold_pct,
        settings.critical_threshold_pct,
    );

    let title_str = build_menu_bar_title(
        &visible_providers,
        fraction,
        is_error,
        &settings.menu_bar_display_mode,
    );

    let mut cache = tray_cache().lock().unwrap_or_else(|e| e.into_inner());

    if let Some(tray) = app.tray_by_id(TRAY_ID) {
        if cache.icon_key != Some(icon_key) {
            let icon = render_quota_tray_icon(
                fraction,
                is_error,
                has_reset_alert,
                settings.warn_threshold_pct,
                settings.critical_threshold_pct,
            );
            let _ = tray.set_icon(Some(icon));
            cache.icon_key = Some(icon_key);
        }
        #[cfg(any(target_os = "macos", target_os = "linux"))]
        {
            if cache.title.as_deref() != Some(title_str.as_str()) {
                let title_opt = (!title_str.is_empty()).then_some(title_str.as_str());
                let _ = tray.set_title(title_opt);
                cache.title = Some(title_str);
            }
        }
        #[cfg(not(any(target_os = "macos", target_os = "linux")))]
        {
            let _ = title_str;
        }
        if cache.tooltip.as_deref() != Some(tooltip.as_str()) {
            let _ = tray.set_tooltip(Some(tooltip.clone()));
            cache.tooltip = Some(tooltip);
        }
    }

    if let Some(ref item) = handles.summary_item {
        let summary = summarize_providers(&visible_providers);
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
        } else if is_snoozed(settings, now_utc) {
            "Reset Watch: Snoozed".to_string()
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

    if let Some(ref item) = handles.snooze_item {
        let snoozed_now = is_snoozed(settings, now_utc);
        if cache.snooze_checked != Some(snoozed_now) {
            let _ = item.set_checked(snoozed_now);
            cache.snooze_checked = Some(snoozed_now);
        }
    }
}

pub fn check_manual_service_alert(
    app: &AppHandle,
    svc: &ManualService,
    settings: &AppSettings,
    alert_levels: &mut HashMap<String, u8>,
) {
    if is_alert_silenced(settings, Utc::now()) {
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
/// Respects Quiet Hours and active Alert Snooze.
pub async fn evaluate_manual_reminders_now(app: &AppHandle) {
    let state = app.state::<AppState>();
    let now_utc = Utc::now();
    let (storage_handle, reminders_to_save, alert_opt, settings_snap) = {
        let mut guard = state.inner.lock().await;
        let mut settings_copy = guard.settings.clone();
        if is_alert_silenced(&settings_copy, now_utc) {
            settings_copy.notifications_enabled = false;
        }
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

/// Refills cards whose scheduled reset has passed. Takes `write_lock` like every other
/// Vault change, so it can neither overwrite nor be overwritten by a concurrent edit.
async fn apply_due_manual_resets(state: &AppState, now: DateTime<Utc>) {
    let _write_guard = state.write_lock.lock().await;
    let (storage, next) = {
        let guard = state.inner.lock().await;
        let mut next = guard.manual_services.clone();
        if !process_manual_service_resets(&mut next, now) {
            return;
        }
        (guard.storage.clone(), next)
    };
    // Keep the old state if it can't be saved; the next poll tries again
    if storage.save_manual_services_async(next.clone()).await.is_err() {
        return;
    }
    let mut guard = state.inner.lock().await;
    guard.manual_services = next;
    guard.revision = guard.revision.wrapping_add(1);
}

/// Combines a fresh result with what is on screen. A failed fetch keeps the last good
/// reading (with its age in `last_ok_at`) instead of blanking the card.
fn merge_provider_snapshot(
    previous: Option<&ProviderSnapshot>,
    mut fresh: ProviderSnapshot,
    now: DateTime<Utc>,
) -> ProviderSnapshot {
    if fresh.status == "ok" {
        fresh.last_ok_at = Some(fresh.updated_at.clone());
        return fresh;
    }
    let Some(prev) = previous else {
        return fresh;
    };
    fresh.last_ok_at = prev
        .last_ok_at
        .clone()
        .or_else(|| (prev.status == "ok").then(|| prev.updated_at.clone()));
    if fresh.last_ok_at.is_none() {
        return fresh;
    }
    if fresh.groups.is_empty() {
        fresh.groups = prev.groups.clone();
        for bucket in fresh.groups.iter_mut().flat_map(|g| g.buckets.iter_mut()) {
            // A reading from before the reset says nothing about the new cycle
            let reset_passed = bucket
                .reset_time
                .as_deref()
                .and_then(|s| DateTime::parse_from_rfc3339(s).ok())
                .is_some_and(|dt| dt.with_timezone(&Utc) <= now);
            bucket.expired |= reset_passed;
        }
    }
    if fresh.metrics.is_empty() {
        fresh.metrics = prev.metrics.clone();
    }
    if fresh.token_usage.is_none() {
        fresh.token_usage = prev.token_usage;
    }
    if fresh.daily_activity.is_empty() {
        fresh.daily_activity = prev.daily_activity.clone();
    }
    fresh
}

fn commit_provider_snapshot(inner: &mut SharedInner, fresh: ProviderSnapshot) {
    let slot = inner.providers.iter().position(|p| p.id == fresh.id);
    let merged = merge_provider_snapshot(slot.map(|i| &inner.providers[i]), fresh, Utc::now());
    match slot {
        Some(i) => inner.providers[i] = merged,
        None => inner.providers.push(merged),
    }
    inner.providers =
        order_and_filter_providers(std::mem::take(&mut inner.providers), &inner.settings);
    inner.revision = inner.revision.wrapping_add(1);
}

/// Seconds to wait before retrying a failing provider in the background. One failure is
/// retried on the normal schedule, then the wait doubles up to 10 minutes.
fn failure_backoff_secs(base_interval: u64, failures: u32) -> u64 {
    if failures < 2 {
        return 0;
    }
    base_interval
        .saturating_mul(1u64 << (failures - 1).min(6))
        .min(base_interval.max(600))
}

/// Fetches one provider and commits the result. Holding the provider's lock from fetch to
/// commit means an older result can never replace a newer one.
async fn refresh_provider(app: &AppHandle, provider: &dyn UsageProvider, settings: &AppSettings) {
    let state = app.state::<AppState>();
    let _provider_guard = match state.provider_locks.get(provider.id()) {
        Some(lock) => Some(lock.lock().await),
        None => None,
    };
    let fresh = provider.fetch(settings).await;
    let mut guard = state.inner.lock().await;
    if fresh.status == "ok" {
        guard.provider_failures.remove(provider.id());
    } else {
        let count = guard
            .provider_failures
            .get(provider.id())
            .map_or(0, |f| f.count);
        guard.provider_failures.insert(
            provider.id().to_string(),
            ProviderFailure {
                count: count.saturating_add(1),
                last_at: Instant::now(),
            },
        );
    }
    commit_provider_snapshot(&mut guard, fresh);
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum LevelAlert {
    Low,
    Critical,
    Back,
}

/// Remaining % from which a limit that had run low counts as available again. Kept high so
/// a rolling window that slowly recovers doesn't send an alert at every step.
const QUOTA_BACK_PCT: f64 = 80.0;

/// Next alert level (0 ok, 1 low, 2 critical) and the alert to send, if any.
/// `remaining_pct` is `None` once the limit's reset has passed.
fn next_alert_level(
    previous: u8,
    remaining_pct: Option<f64>,
    warn_pct: f64,
    critical_pct: f64,
) -> (u8, Option<LevelAlert>) {
    let Some(pct) = remaining_pct else {
        return (0, (previous > 0).then_some(LevelAlert::Back));
    };
    if pct <= critical_pct && previous < 2 {
        (2, Some(LevelAlert::Critical))
    } else if pct <= warn_pct && pct > critical_pct && previous < 1 {
        (1, Some(LevelAlert::Low))
    } else if pct > warn_pct + 5.0 && previous > 0 {
        (0, (pct >= QUOTA_BACK_PCT).then_some(LevelAlert::Back))
    } else {
        (previous, None)
    }
}

/// Records history, sends alerts and saves state for the providers in `fresh_ids`, whose
/// snapshots are already in `inner`. `full_poll` also evaluates Vault reminders.
async fn finish_refresh(app: &AppHandle, fresh_ids: &[String], full_poll: bool) -> DashboardPayload {
    let state = app.state::<AppState>();
    let now_utc = Utc::now();
    let now_str = now_utc.to_rfc3339();
    let mut alerts_to_send: Vec<(String, String, SoundCue)> = Vec::new();
    apply_due_manual_resets(&state, now_utc).await;
    let commit_guard = state.commit_lock.lock().await;
    let (
        storage_handle,
        history_delta_to_save,
        reminders_to_save,
        checkins_to_save,
        cached_snap_to_save,
        settings_snapshot,
        manual_snapshot,
        tray_handles,
    ) = {
        let mut guard = state.inner.lock().await;
        guard.revision = guard.revision.wrapping_add(1);
        // Only full fleet polls advance `last_poll_at` so single-provider refreshes
        // (e.g. Claude watcher) never mask stale Antigravity/Codex readings (EXT-046).
        if full_poll || guard.last_poll_at.is_none() {
            guard.last_poll_at = Some(now_str.clone());
        }

        // Only record history and evaluate alerts against providers that were freshly fetched
        // on this poll (prevents fast-path Claude refreshes from acting on stale AGY/Codex data).
        let fresh_snapshots: Vec<ProviderSnapshot> = guard
            .providers
            .iter()
            .filter(|p| fresh_ids.contains(&p.id))
            .cloned()
            .collect();

        let mut history_clone = std::mem::take(&mut guard.history);
        let delta = AppStorage::record_snapshot_history(&mut history_clone, &fresh_snapshots);
        let history_delta_to_save = if !delta.is_empty() {
            guard.cached_burn_rates = compute_burn_rates(&history_clone);
            let seq = guard.storage.next_history_seq();
            // Only clone full history when compaction is actually due (EXT-013)
            let full_for_compact = guard
                .storage
                .needs_history_compact(delta.len())
                .then(|| history_clone.clone());
            Some((seq, delta, full_for_compact))
        } else {
            None
        };
        guard.history = history_clone;

        let silenced = is_alert_silenced(&guard.settings, now_utc);

        if !silenced {
            let warn_pct = guard.settings.warn_threshold_pct as f64;
            let crit_pct = guard.settings.critical_threshold_pct as f64;

            for provider in &fresh_snapshots {
                if provider.status != "ok" || is_provider_muted(&guard.settings, &provider.id) {
                    continue;
                }
                for group in &provider.groups {
                    for bucket in &group.buckets {
                        if bucket.window == "prepaid" || bucket.unknown || bucket.stale {
                            continue;
                        }
                        let rem_pct = bucket.remaining_fraction * 100.0;
                        let previous = *guard.alert_levels_sent.get(&bucket.id).unwrap_or(&0);
                        let (level, alert) = next_alert_level(
                            previous,
                            (!bucket.expired).then_some(rem_pct),
                            warn_pct,
                            crit_pct,
                        );
                        guard.alert_levels_sent.insert(bucket.id.clone(), level);

                        let place =
                            format!("{} — {} ({})", provider.name, group.name, bucket.window);
                        match alert {
                            Some(LevelAlert::Critical) => alerts_to_send.push((
                                format!("Critical: {}", place),
                                format!(
                                    "Only {:.0}% remaining on {} ({}).",
                                    rem_pct, group.name, bucket.name
                                ),
                                SoundCue::LowQuotaCritical,
                            )),
                            Some(LevelAlert::Low) => alerts_to_send.push((
                                format!("Low Quota: {}", place),
                                format!(
                                    "{:.0}% remaining on {} ({}).",
                                    rem_pct, group.name, bucket.name
                                ),
                                SoundCue::LowQuotaWarn,
                            )),
                            Some(LevelAlert::Back) if guard.settings.quota_back_alerts_enabled => {
                                alerts_to_send.push((
                                    format!("Quota Is Back: {}", place),
                                    if bucket.expired {
                                        "The limit has reset. You can use it again.".to_string()
                                    } else {
                                        format!("{:.0}% available again.", rem_pct)
                                    },
                                    SoundCue::ResetReminder,
                                ))
                            }
                            Some(LevelAlert::Back) | None => {}
                        }
                    }
                }
            }
        }

        // Always evaluate reset reminders (live providers + scheduled manual services on full polls)
        // so expired tracker entries get pruned and UI/desktop reminders stay 100% consistent.
        let mut settings_copy = guard.settings.clone();
        if silenced {
            settings_copy.notifications_enabled = false;
        }
        let manual_copy = guard.manual_services.clone();
        let expiring_all = if full_poll {
            collect_all_expiring_quotas(&fresh_snapshots, &manual_copy, &settings_copy, now_utc)
        } else {
            collect_all_expiring_quotas(&fresh_snapshots, &[], &settings_copy, now_utc)
        };
        let (due_resets, state_mutated) = evaluate_reset_reminders_for_items(
            expiring_all,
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
        if !silenced {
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

        let cached_snap = CachedSnapshotFile {
            providers: guard.providers.clone(),
            last_poll_at: guard.last_poll_at.clone(),
        };

        (
            guard.storage.clone(),
            history_delta_to_save,
            reminders_to_save,
            checkins_to_save,
            cached_snap,
            guard.settings.clone(),
            manual_copy,
            guard.tray_handles.clone(),
        )
    };

    if let Some((seq, delta, full_hist)) = history_delta_to_save {
        if let Err(err) = storage_handle
            .append_history_delta_async(seq, delta, full_hist)
            .await
        {
            crate::logging::log_err("history", "append delta", err);
        }
    }
    if let Some(rem) = reminders_to_save {
        if let Err(err) = storage_handle.save_reset_reminder_state_async(rem).await {
            crate::logging::log_err("reminders", "save reset reminder state", err);
        }
    }
    if let Some(checkins) = checkins_to_save {
        if let Err(err) = storage_handle.save_stale_checkins_async(checkins).await {
            crate::logging::log_err("reminders", "save stale check-ins", err);
        }
    }
    let snapshots = cached_snap_to_save.providers.clone();
    if let Err(err) = storage_handle
        .save_last_snapshot_async(cached_snap_to_save)
        .await
    {
        crate::logging::log_err("snapshot", "save last snapshot cache", err);
    }
    drop(commit_guard);
    state.persist_alert_levels().await;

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
    if state.window_visible.load(Ordering::Acquire) {
        state.pending_ui_sync.store(false, Ordering::Release);
        let _ = app.emit(EVENT_STATE_UPDATED, &payload);
    } else {
        state.pending_ui_sync.store(true, Ordering::Release);
    }
    payload
}

pub async fn sync_manual_service_by_id(
    app: &AppHandle,
    service_id: &str,
) -> Result<DashboardPayload, String> {
    sync_manual_service_with_cache(app, service_id, None).await
}

type BalanceReadingCache = HashMap<(String, String), Result<ApiBalanceReading, String>>;

async fn sync_manual_service_with_cache(
    app: &AppHandle,
    service_id: &str,
    cached_readings: Option<&BalanceReadingCache>,
) -> Result<DashboardPayload, String> {
    let state = app.state::<AppState>();
    let target = {
        let guard = state.inner.lock().await;
        guard
            .manual_services
            .iter()
            .find(|s| s.id == service_id)
            .cloned()
    };
    let Some(svc) = target else {
        return Err("Service not found.".to_string());
    };
    let Some(api_provider) = svc.api_provider.clone() else {
        return Err("This service does not have an API balance provider configured.".to_string());
    };
    let sid_clone = service_id.to_string();
    let api_key = tokio::task::spawn_blocking(move || {
        load_api_key(&sid_clone).ok_or_else(|| missing_key_message(&sid_clone).to_string())
    })
    .await
    .map_err(|e| e.to_string())??;

    // Reuse a fresh reading from the same poll cycle if this card shares an API key (EXT-031)
    let result = match cached_readings.and_then(|map| map.get(&(api_provider.clone(), api_key.clone()))) {
        Some(reused) => reused.clone(),
        None => fetch_manual_api_balance(&api_provider, &api_key).await,
    };

    enum SyncPersistMode {
        None,
        ErrorOnly,
        Material,
    }

    let _write_guard = state.write_lock.lock().await;
    let now = Utc::now().to_rfc3339();
    let (storage, services_to_save, updated_svc, persist_mode) = {
        let guard = state.inner.lock().await;
        let mut next = guard.manual_services.clone();
        let mut matched = None;
        let mut mode = SyncPersistMode::None;
        if let Some(slot) = next.iter_mut().find(|s| s.id == service_id) {
            match &result {
                Ok(reading) => {
                    if apply_balance_reading(slot, reading, now) {
                        mode = SyncPersistMode::Material;
                    }
                }
                Err(err) => {
                    if slot.last_sync_error.as_deref() != Some(err.as_str()) {
                        slot.last_sync_error = Some(err.clone());
                        mode = SyncPersistMode::ErrorOnly;
                    }
                }
            }
            matched = Some(slot.clone());
        }
        (guard.storage.clone(), next, matched, mode)
    };

    if updated_svc.is_some() {
        // Avoid rewriting manual_services.json + rotating .bak on unchanged sync ticks (EXT-036)
        match persist_mode {
            SyncPersistMode::Material => {
                storage
                    .save_manual_services_async(services_to_save.clone())
                    .await?;
            }
            SyncPersistMode::ErrorOnly => {
                storage
                    .save_manual_services_no_backup_async(services_to_save.clone())
                    .await?;
            }
            SyncPersistMode::None => {}
        }
        let (providers_snap, manual_snap, settings_snap, tray_handles) = {
            let mut guard = state.inner.lock().await;
            guard.manual_services = services_to_save;
            guard.revision = guard.revision.wrapping_add(1);
            if let Some(ref svc_ref) = updated_svc {
                let settings_copy = guard.settings.clone();
                check_manual_service_alert(
                    app,
                    svc_ref,
                    &settings_copy,
                    &mut guard.alert_levels_sent,
                );
            }
            (
                guard.providers.clone(),
                guard.manual_services.clone(),
                guard.settings.clone(),
                guard.tray_handles.clone(),
            )
        };
        update_tray_appearance(
            app,
            &providers_snap,
            &manual_snap,
            &settings_snap,
            &tray_handles,
        );
    }

    if let Err(err) = result {
        if state.window_visible.load(Ordering::Acquire) {
            let payload = state.build_payload(app).await;
            let _ = app.emit(EVENT_STATE_UPDATED, &payload);
        } else {
            state.pending_ui_sync.store(true, Ordering::Release);
        }
        return Err(err);
    }

    state.persist_alert_levels().await;
    let payload = state.build_payload(app).await;
    if state.window_visible.load(Ordering::Acquire) {
        state.pending_ui_sync.store(false, Ordering::Release);
        let _ = app.emit(EVENT_STATE_UPDATED, &payload);
    } else {
        state.pending_ui_sync.store(true, Ordering::Release);
    }
    Ok(payload)
}

/// How long a deleted card's API key is kept, comfortably longer than the Undo toast.
const KEY_DELETE_GRACE_SECS: i64 = 60;

/// Removes the stored API keys of deleted cards once they can no longer be restored.
/// The list is saved, so quitting within the grace period doesn't leave keys behind.
pub fn schedule_key_cleanup(app: &AppHandle, service_ids: Vec<String>) {
    if service_ids.is_empty() {
        return;
    }
    let handle = app.clone();
    tauri::async_runtime::spawn(async move {
        {
            let state = handle.state::<AppState>();
            let _write_guard = state.write_lock.lock().await;
            let storage = state.inner.lock().await.storage.clone();
            let due = Utc::now().timestamp() + KEY_DELETE_GRACE_SECS;
            let mut pending = storage.load_pending_key_deletes();
            pending.extend(service_ids.into_iter().map(|id| (id, due)));
            let _ = storage.save_pending_key_deletes_async(pending).await;
        }
        tokio::time::sleep(Duration::from_secs(KEY_DELETE_GRACE_SECS as u64 + 1)).await;
        purge_deleted_service_keys(&handle, false).await;
    });
}

/// `after_restart` ignores the grace period, since Undo doesn't survive a restart.
pub async fn purge_deleted_service_keys(app: &AppHandle, after_restart: bool) {
    let state = app.state::<AppState>();
    let _write_guard = state.write_lock.lock().await;
    let (storage, live_ids, undoable_ids) = {
        let guard = state.inner.lock().await;
        let ids: HashSet<String> = guard.manual_services.iter().map(|s| s.id.clone()).collect();
        // Cards an import undo would bring back; their keys wait until the undo is gone
        let undoable: HashSet<String> = guard
            .import_undo
            .iter()
            .flat_map(|undo| undo.services.iter().map(|s| s.id.clone()))
            .collect();
        (guard.storage.clone(), ids, undoable)
    };
    let pending = storage.load_pending_key_deletes();
    if pending.is_empty() {
        return;
    }
    let now_epoch = Utc::now().timestamp();
    let (to_delete, mut keep) =
        split_pending_key_deletes(pending, &live_ids, &undoable_ids, now_epoch, after_restart);
    let failed = tokio::task::spawn_blocking(move || {
        to_delete
            .into_iter()
            .filter(|id| delete_api_key(id).is_err())
            .collect::<Vec<_>>()
    })
    .await
    .unwrap_or_default();
    // For example a locked keyring; try again at the next start
    keep.extend(failed.into_iter().map(|id| (id, now_epoch)));
    let _ = storage.save_pending_key_deletes_async(keep).await;
}

/// Splits pending deletions into keys to remove now and entries to keep waiting.
/// Cards that were restored drop out of both. Cards an import undo can still restore
/// keep waiting; `after_restart` deletes them too, since the undo doesn't survive a restart.
fn split_pending_key_deletes(
    pending: HashMap<String, i64>,
    live_ids: &HashSet<String>,
    undoable_ids: &HashSet<String>,
    now_epoch: i64,
    after_restart: bool,
) -> (Vec<String>, HashMap<String, i64>) {
    let mut to_delete = Vec::new();
    let mut keep = HashMap::new();
    for (id, due) in pending {
        if live_ids.contains(&id) {
            continue;
        }
        if after_restart || (due <= now_epoch && !undoable_ids.contains(&id)) {
            to_delete.push(id);
        } else {
            keep.insert(id, due);
        }
    }
    (to_delete, keep)
}

async fn sync_linked_manual_services(
    app: AppHandle,
    cached_readings: Arc<BalanceReadingCache>,
) {
    let state = app.state::<AppState>();
    let linked_ids: Vec<String> = {
        let guard = state.inner.lock().await;
        guard
            .manual_services
            .iter()
            .filter(|s| s.api_provider.is_some() && s.has_api_key)
            .map(|s| s.id.clone())
            .collect()
    };
    if linked_ids.is_empty() {
        return;
    }
    // Fetch linked manual API balances concurrently so a slow endpoint never blocks others
    let mut set = JoinSet::new();
    for id in linked_ids {
        let handle = app.clone();
        let cache = cached_readings.clone();
        set.spawn(async move {
            let _ = sync_manual_service_with_cache(&handle, &id, Some(cache.as_ref())).await;
        });
    }
    while set.join_next().await.is_some() {}
}

pub async fn poll_once(app: &AppHandle) -> DashboardPayload {
    poll_once_inner(app, true).await
}

pub async fn poll_once_background(app: &AppHandle) -> DashboardPayload {
    poll_once_inner(app, false).await
}

async fn poll_once_inner(app: &AppHandle, force_diagnostics: bool) -> DashboardPayload {
    let (payload, should_sync_vault, cached_balance_readings) = {
        let state = app.state::<AppState>();
        let _flight_guard = state.poll_lock.lock().await;

        let window_visible = state.window_visible.load(Ordering::Acquire);
        let (settings_snapshot, backing_off, balance_due) = {
            let guard = state.inner.lock().await;
            // Manual refreshes and an open window always retry right away
            let use_backoff =
                !force_diagnostics && guard.settings.smart_polling_enabled && !window_visible;
            let base = guard.settings.poll_interval_secs.max(15);
            let backing_off: HashSet<String> = guard
                .provider_failures
                .iter()
                .filter(|(_, f)| {
                    use_backoff
                        && f.last_at.elapsed().as_secs() < failure_backoff_secs(base, f.count)
                })
                .map(|(id, _)| id.clone())
                .collect();
            let balance_due = force_diagnostics
                || guard
                    .last_balance_poll_at
                    .is_none_or(|t| t.elapsed().as_secs() >= BALANCE_MIN_POLL_SECS);
            (guard.settings.clone(), backing_off, balance_due)
        };

        // Shut down the persistent Codex child when Codex is hidden (EXT-017)
        if settings_snapshot
            .hidden_providers
            .iter()
            .any(|h| h == "codex")
        {
            shutdown_codex_client().await;
        }

        let live_providers: Vec<_> = build_live_providers()
            .into_iter()
            .filter(|p| !settings_snapshot.hidden_providers.iter().any(|h| h == p.id()))
            .filter(|p| !backing_off.contains(p.id()))
            .collect();

        let diag_handle = if force_diagnostics {
            let cfg_for_diag = settings_snapshot.clone();
            Some(tokio::task::spawn_blocking(move || {
                collect_cli_diagnostics(&cfg_for_diag)
            }))
        } else {
            None
        };

        let mut balance_skip_ids: HashSet<String> = settings_snapshot
            .hidden_providers
            .iter()
            .cloned()
            .collect();
        for id in ["deepseek-api", "openrouter-api"] {
            if backing_off.contains(id) || !balance_due {
                balance_skip_ids.insert(id.to_string());
            }
        }
        let cfg_for_balances = settings_snapshot.clone();
        let balances_handle = tokio::spawn(async move {
            fetch_optional_api_balances(&cfg_for_balances, &balance_skip_ids).await
        });

        // Progressive JoinSet streaming: update UI immediately as each CLI provider arrives
        // without firing per-provider alerts mid-batch.
        let mut join_set = JoinSet::new();
        for provider in live_providers {
            let cfg = settings_snapshot.clone();
            let app = app.clone();
            join_set.spawn(async move {
                refresh_provider(&app, provider.as_ref(), &cfg).await;
                provider.id().to_string()
            });
        }

        let total_expected = join_set.len();
        let mut fresh_ids: Vec<String> = Vec::with_capacity(total_expected + 2);
        while let Some(res) = join_set.join_next().await {
            let Ok(pid) = res else { continue };
            fresh_ids.push(pid);

            // Emit lightweight progressive UI update ONLY when flyout is visible
            if fresh_ids.len() < total_expected {
                let (providers, manual, settings, tray_handles) = {
                    let guard = state.inner.lock().await;
                    (
                        guard.providers.clone(),
                        guard.manual_services.clone(),
                        guard.settings.clone(),
                        guard.tray_handles.clone(),
                    )
                };
                update_tray_appearance(app, &providers, &manual, &settings, &tray_handles);
                if state.window_visible.load(Ordering::Acquire) {
                    let partial_payload = state.build_payload(app).await;
                    let _ = app.emit(EVENT_STATE_UPDATED, &partial_payload);
                } else {
                    state.pending_ui_sync.store(true, Ordering::Release);
                }
            }
        }

        let mut cached_readings = HashMap::new();
        if let Ok(mut batch) = balances_handle.await {
            cached_readings = batch.readings_by_key;
            let peaks_to_save = {
                let mut guard = state.inner.lock().await;
                if balance_due {
                    guard.last_balance_poll_at = Some(Instant::now());
                }
                // Drop balance cards whose API key was removed (but keep cards that were merely skipped/backing off)
                guard.providers.retain(|p| {
                    !matches!(p.id.as_str(), "deepseek-api" | "openrouter-api")
                        || batch.configured_ids.contains(&p.id)
                });
                let mut changed = false;
                for fetch in &mut batch.fetches {
                    changed |= apply_balance_peak(fetch, &mut guard.balance_peaks);
                }
                for fetch in batch.fetches {
                    fresh_ids.push(fetch.snapshot.id.clone());
                    commit_provider_snapshot(&mut guard, fetch.snapshot);
                }
                changed.then(|| (guard.storage.clone(), guard.balance_peaks.clone()))
            };
            if let Some((storage, peaks)) = peaks_to_save {
                if let Err(err) = storage.save_balance_peaks_async(peaks).await {
                    crate::logging::log_err("balances", "save balance peaks", err);
                }
            }
        }

        let any_failing = {
            let guard = state.inner.lock().await;
            guard.providers.iter().any(|s| s.status != "ok")
        };
        if let Some(dh) = diag_handle {
            if let Ok(diags) = dh.await {
                let mut guard = state.inner.lock().await;
                guard.cli_diagnostics = diags;
            }
        } else if any_failing {
            let cfg_for_diag = settings_snapshot.clone();
            if let Ok(diags) =
                tokio::task::spawn_blocking(move || collect_cli_diagnostics(&cfg_for_diag)).await
            {
                let mut guard = state.inner.lock().await;
                guard.cli_diagnostics = diags;
            }
        }

        // Single batch commit: 1 last_snapshot.json write, 1 grouped alert batch, 1 sound cue
        let payload = finish_refresh(app, &fresh_ids, true).await;
        (payload, balance_due, Arc::new(cached_readings))
    };

    // Spawn linked manual API syncs detached OUTSIDE `poll_lock` on the balance cadence,
    // reusing any readings already fetched for matching keys (EXT-031).
    if should_sync_vault {
        tauri::async_runtime::spawn(sync_linked_manual_services(
            app.clone(),
            cached_balance_readings,
        ));
    }

    payload
}

/// Fast-path refresh for a single provider (e.g. Claude statusline telemetry update
/// or per-provider refresh/retry button, including API-balance providers) without re-running other CLIs.
pub async fn poll_single_provider(app: &AppHandle, provider_id: &str) -> DashboardPayload {
    let settings_snapshot = app.state::<AppState>().inner.lock().await.settings.clone();
    if let Some(provider) = build_live_providers()
        .into_iter()
        .find(|p| p.id() == provider_id)
    {
        refresh_provider(app, provider.as_ref(), &settings_snapshot).await;
    } else if matches!(provider_id, "deepseek-api" | "openrouter-api") {
        // Support per-card Retry/Refresh on API-balance cards (EXT-038)
        if let Some(mut fetch) = fetch_single_api_balance(provider_id, &settings_snapshot).await {
            let state = app.state::<AppState>();
            let peaks_to_save = {
                let mut guard = state.inner.lock().await;
                let changed = apply_balance_peak(&mut fetch, &mut guard.balance_peaks);
                commit_provider_snapshot(&mut guard, fetch.snapshot);
                changed.then(|| (guard.storage.clone(), guard.balance_peaks.clone()))
            };
            if let Some((storage, peaks)) = peaks_to_save {
                if let Err(err) = storage.save_balance_peaks_async(peaks).await {
                    crate::logging::log_err("balances", "save balance peaks", err);
                }
            }
        }
    }
    finish_refresh(app, &[provider_id.to_string()], false).await
}

/// Native OS file watcher (FSEvents on macOS, ReadDirectoryChangesW on Windows,
/// inotify on Linux) watching `~/.claude` for telemetry updates (debounced 250ms, min 1s interval).
/// If `~/.claude` does not exist yet, re-checks every 60s or when the bridge is toggled.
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

        let mut watcher = match watcher_res {
            Ok(w) => w,
            Err(err) => {
                crate::logging::log_err("watcher", "create Claude telemetry watcher", err);
                return;
            }
        };

        if let Err(err) = watcher.watch(&claude_dir, RecursiveMode::NonRecursive) {
            crate::logging::log_err("watcher", "watch Claude directory", err);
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

        // Give a freshly resumed WebView2 a brief beat to finish waking its JS loop before emitting
        tokio::time::sleep(Duration::from_millis(35)).await;
        // Flush any state changes accumulated while the flyout was hidden in the tray
        if state.pending_ui_sync.swap(false, Ordering::AcqRel) {
            let payload = state.build_payload(&app).await;
            let _ = app.emit(EVENT_STATE_UPDATED, &payload);
        }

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
            let (base_interval, smart_polling, notify, all_calm) = {
                let state = app.state::<AppState>();
                let guard = state.inner.lock().await;
                let now_utc = Utc::now();
                let warn_frac = (guard.settings.warn_threshold_pct as f64 / 100.0).clamp(0.05, 0.95);
                // Failing providers have their own backoff and must not keep healthy ones busy
                let any_low_or_soon = guard.providers.iter().any(|p| {
                    p.status == "ok"
                        && p.groups.iter().flat_map(|g| g.buckets.iter()).any(|b| {
                            if !b.has_reading() {
                                return false;
                            }
                            if b.remaining_fraction <= warn_frac {
                                return true;
                            }
                            b.reset_time
                                .as_deref()
                                .and_then(|s| DateTime::parse_from_rfc3339(s).ok())
                                .map(|dt| (dt.with_timezone(&Utc) - now_utc).num_seconds() <= 7_200)
                                .unwrap_or(false)
                        })
                });
                (
                    guard.settings.poll_interval_secs.max(15),
                    guard.settings.smart_polling_enabled,
                    state.poll_trigger.clone(),
                    !any_low_or_soon,
                )
            };

            let window_hidden = !app
                .get_webview_window("main")
                .and_then(|w| w.is_visible().ok())
                .unwrap_or(false);

            let interval_secs = if smart_polling && window_hidden && all_calm {
                (base_interval.saturating_mul(2)).min(600)
            } else {
                base_interval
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

    #[test]
    fn low_alerts_fire_once_and_quota_back_only_after_running_low() {
        use LevelAlert::*;
        let step = |previous, pct| next_alert_level(previous, pct, 20.0, 10.0);
        assert_eq!(step(0, Some(60.0)), (0, None));
        assert_eq!(step(0, Some(18.0)), (1, Some(Low)));
        assert_eq!(step(1, Some(17.0)), (1, None));
        assert_eq!(step(1, Some(5.0)), (2, Some(Critical)));
        assert_eq!(step(2, Some(5.0)), (2, None));
        assert_eq!(step(2, Some(100.0)), (0, Some(Back)));
        assert_eq!(step(2, None), (0, Some(Back)), "reset passed");
        assert_eq!(step(0, Some(100.0)), (0, None), "no second alert");
        assert_eq!(step(0, None), (0, None), "it never ran low");
        assert_eq!(step(1, Some(40.0)), (0, None), "partial recovery isn't a reset");
    }

    #[test]
    fn muting_covers_one_provider_or_one_reset_cycle() {
        let now = Utc::now();
        let reset = now + ChronoDuration::hours(5);
        let provider = |at: DateTime<Utc>| {
            make_provider("codex", "Codex", "codex-weekly", "weekly", 0.7, Some(at.to_rfc3339()))
        };
        let due = |settings: &AppSettings, at: DateTime<Utc>, now: DateTime<Utc>| {
            evaluate_reset_reminders(&[provider(at)], settings, now, &mut HashMap::new()).0.len()
        };
        let mut settings = AppSettings::default();
        assert_eq!(due(&settings, reset, now), 1);

        settings.muted_reset_cycles =
            std::collections::BTreeMap::from([("codex-weekly".to_string(), reset.timestamp())]);
        assert_eq!(due(&settings, reset, now), 0);
        let shown = collect_expiring_quotas(&[provider(reset)], &settings, now);
        assert!(shown[0].muted, "still listed in the app");
        let week = ChronoDuration::days(7);
        assert_eq!(due(&settings, reset + week, now + week), 1, "the next cycle reminds again");

        settings.muted_reset_cycles.clear();
        settings.muted_providers = vec!["codex".to_string()];
        assert_eq!(due(&settings, reset, now), 0);
    }

    #[tokio::test]
    async fn sent_alert_levels_survive_a_restart() {
        let dir = std::env::temp_dir().join(format!("ai-arsenal-test-{}", uuid::Uuid::new_v4()));
        let storage = AppStorage::new(dir.clone());
        let state = AppState::new(storage.clone());
        state.inner.lock().await.alert_levels_sent =
            HashMap::from([("codex-5h".to_string(), 2), ("claude-5h".to_string(), 0)]);
        state.persist_alert_levels().await;

        let restarted = AppState::new(storage);
        let levels = restarted.inner.lock().await.alert_levels_sent.clone();
        assert_eq!(levels, HashMap::from([("codex-5h".to_string(), 2)]));
        let _ = fs::remove_dir_all(dir);
    }


    #[test]
    fn a_used_up_pool_does_not_hide_the_pools_that_still_work() {
        let mut agy = make_provider("antigravity", "Antigravity", "gemini-5h", "5h", 0.68, None);
        let partner = make_provider("x", "x", "3p-weekly", "weekly", 0.0, None);
        agy.groups.extend(partner.groups);
        assert_eq!(lowest_bucket_in(&[agy.clone()], None), Some(0.68));

        // Low but not empty still counts, and so does an empty pool when nothing else is left
        agy.groups[1].buckets[0].remaining_fraction = 0.04;
        assert_eq!(lowest_bucket_in(&[agy.clone()], None), Some(0.04));
        agy.groups[0].buckets[0].remaining_fraction = 0.0;
        agy.groups[1].buckets[0].remaining_fraction = 0.0;
        assert_eq!(lowest_bucket_in(&[agy], None), Some(0.0));
    }

    #[test]
    fn prepaid_balances_show_money_instead_of_a_percentage() {
        let mut deepseek = make_provider("deepseek-api", "DeepSeek", "ds", "prepaid", 0.1, None);
        deepseek.badge = Some("$4.20".to_string());
        let codex = make_provider("codex", "Codex", "codex-5h", "5h", 0.6, None);
        let providers = [deepseek, codex];
        assert_eq!(lowest_bucket_in(&providers, None), Some(0.6));
        assert_eq!(summarize_providers(&providers), "DeepSeek: $4.20 • Codex: 60%");
        assert_eq!(build_menu_bar_title(&providers, Some(0.6), false, "multi_summary"), "C:60");
    }


    #[test]
    fn failing_provider_backs_off_but_never_beyond_ten_minutes() {
        let waits: Vec<u64> = (0..8).map(|n| failure_backoff_secs(60, n)).collect();
        assert_eq!(waits, [0, 0, 120, 240, 480, 600, 600, 600]);
        assert_eq!(failure_backoff_secs(900, 5), 900, "never faster than the base interval");
    }

    #[test]
    fn failed_fetch_keeps_the_last_good_reading() {
        let now = Utc::now();
        let later = (now + ChronoDuration::hours(3)).to_rfc3339();
        let mut good = make_provider("codex", "Codex", "codex-5h", "5h", 0.42, Some(later));
        good.updated_at = "t-good".to_string();
        let good = merge_provider_snapshot(None, good, now);

        let mut failed = make_provider("codex", "Codex", "x", "5h", 0.0, None);
        failed.status = "error".to_string();
        failed.groups.clear();
        failed.updated_at = "t-fail".to_string();

        let first = merge_provider_snapshot(Some(&good), failed.clone(), now);
        // The time of the good reading survives repeated failures
        let second = merge_provider_snapshot(Some(&first), failed.clone(), now);
        for merged in [&first, &second] {
            assert_eq!(merged.status, "error");
            assert_eq!(merged.last_ok_at.as_deref(), Some("t-good"));
            assert_eq!(merged.groups[0].buckets[0].remaining_fraction, 0.42);
            assert!(!merged.groups[0].buckets[0].expired);
        }
        assert_eq!(lowest_bucket_in(std::slice::from_ref(&second), None), None, "old readings stay off the tray");

        let after_reset =
            merge_provider_snapshot(Some(&second), failed.clone(), now + ChronoDuration::hours(4));
        assert!(after_reset.groups[0].buckets[0].expired);

        assert!(merge_provider_snapshot(None, failed, now).last_ok_at.is_none());
    }

    use crate::models::QuotaGroup;
    use chrono::{Duration as ChronoDuration, TimeZone};

    fn make_service(id: &str, value: f64, max: f64) -> ManualService {
        serde_json::from_value(serde_json::json!({
            "id": id, "name": id, "subtitle": "", "iconKey": "x", "accentColor": "#fff",
            "unit": "usd", "displayMode": "remaining", "currentValue": value, "maxValue": max,
            "resetLabel": null, "notes": "", "updatedAt": ""
        }))
        .unwrap()
    }

    fn local_ts(y: i32, mo: u32, d: u32) -> DateTime<Utc> {
        Local
            .with_ymd_and_hms(y, mo, d, 23, 59, 0)
            .unwrap()
            .with_timezone(&Utc)
    }

    fn local_date(iso: Option<&String>) -> String {
        DateTime::parse_from_rfc3339(iso.unwrap())
            .unwrap()
            .with_timezone(&Local)
            .format("%Y-%m-%d %H:%M")
            .to_string()
    }

    fn reading(remaining: f64, currency: Option<&str>) -> ApiBalanceReading {
        ApiBalanceReading {
            remaining,
            total: None,
            spent: None,
            topped_up: None,
            granted: None,
            is_available: None,
            currency: currency.map(str::to_string),
        }
    }

    #[test]
    fn monthly_auto_reset_returns_to_its_original_day() {
        let mut services = vec![ManualService {
            reset_at: Some(local_ts(2026, 1, 31).to_rfc3339()),
            reset_cadence: Some("monthly".to_string()),
            auto_reset_enabled: true,
            ..make_service("flow", 5.0, 50.0)
        }];
        let mut seen = Vec::new();
        for (month, day) in [(1, 31), (2, 28), (3, 31), (4, 30)] {
            let now = local_ts(2026, month, day) + ChronoDuration::minutes(1);
            assert!(process_manual_service_resets(&mut services, now));
            seen.push(local_date(services[0].reset_at.as_ref()));
        }
        assert_eq!(
            seen,
            ["2026-02-28 23:59", "2026-03-31 23:59", "2026-04-30 23:59", "2026-05-31 23:59"]
        );
        assert_eq!(services[0].current_value, 50.0);
    }

    #[test]
    fn renew_follows_the_cadence_and_skips_missed_cycles() {
        let now = local_ts(2026, 3, 10) + ChronoDuration::minutes(1);
        let renew = |cadence: Option<&str>, reset: DateTime<Utc>| {
            let mut svc = ManualService {
                reset_at: Some(reset.to_rfc3339()),
                reset_cadence: cadence.map(str::to_string),
                ..make_service("x", 5.0, 50.0)
            };
            renew_service(&mut svc, now);
            assert_eq!(svc.current_value, 50.0);
            assert_eq!(svc.reset_at, svc.next_reset_at);
            local_date(svc.reset_at.as_ref())
        };
        assert_eq!(renew(Some("daily"), local_ts(2026, 3, 10)), "2026-03-11 23:59");
        assert_eq!(renew(Some("weekly"), local_ts(2026, 3, 10)), "2026-03-17 23:59");
        assert_eq!(renew(Some("weekly"), local_ts(2026, 2, 17)), "2026-03-17 23:59");
        assert_eq!(renew(None, local_ts(2026, 3, 10)), "2026-04-10 23:59");
        // Renewing early still moves exactly one cycle ahead
        assert_eq!(renew(Some("weekly"), local_ts(2026, 3, 12)), "2026-03-19 23:59");
    }

    #[test]
    fn synced_balance_drops_count_as_spend_after_the_first_sync() {
        let mut svc = make_service("ds", 38.5, 50.0);
        apply_balance_reading(&mut svc, &reading(12.0, None), "t1".to_string());
        assert_eq!(svc.spent_this_month, 0.0, "the first sync only corrects the estimate");
        apply_balance_reading(&mut svc, &reading(9.5, None), "t2".to_string());
        assert_eq!(svc.spent_this_month, 2.5);
        apply_balance_reading(&mut svc, &reading(60.0, None), "t3".to_string());
        assert_eq!((svc.spent_this_month, svc.max_value), (2.5, 60.0), "top-ups aren't spend");

        svc.spent_month_key = Some("2000-01".to_string());
        assert_eq!(with_current_month_spend(&svc).spent_this_month, 0.0);
    }

    #[test]
    fn synced_balance_in_another_currency_is_not_mixed_with_usd() {
        let mut svc = make_service("ds", 40.0, 50.0);
        apply_balance_reading(&mut svc, &reading(10.0, None), "t1".to_string());
        apply_balance_reading(&mut svc, &reading(8.0, Some("CNY")), "t2".to_string());
        assert_eq!(svc.currency.as_deref(), Some("CNY"));
        assert_eq!((svc.current_value, svc.max_value, svc.spent_this_month), (8.0, 8.0, 0.0));
        assert_eq!(format_manual_remaining_label(&svc, 8.0), "¥8.00 left");
    }

    #[test]
    fn deleted_card_keys_wait_for_undo_and_restored_cards_keep_theirs() {
        let pending = HashMap::from([
            ("due".to_string(), 100),
            ("waiting".to_string(), 500),
            ("restored".to_string(), 100),
        ]);
        let live = HashSet::from(["restored".to_string()]);
        let none = HashSet::new();
        let (delete, keep) = split_pending_key_deletes(pending.clone(), &live, &none, 200, false);
        assert_eq!(delete, ["due"]);
        assert_eq!(keep.keys().collect::<Vec<_>>(), ["waiting"]);
        let (mut delete, keep) = split_pending_key_deletes(pending, &live, &none, 200, true);
        delete.sort();
        assert_eq!(delete, ["due", "waiting"]);
        assert!(keep.is_empty());
    }

    #[test]
    fn keys_an_import_undo_can_restore_outlive_the_grace_period() {
        let pending = HashMap::from([
            ("dropped-by-import".to_string(), 100),
            ("deleted".to_string(), 100),
        ]);
        let undoable = HashSet::from(["dropped-by-import".to_string()]);
        let (delete, keep) =
            split_pending_key_deletes(pending.clone(), &HashSet::new(), &undoable, 200, false);
        assert_eq!(delete, ["deleted"]);
        assert_eq!(keep.get("dropped-by-import"), Some(&100));
        // After a restart the undo is gone, so the key goes too
        let (mut delete, keep) =
            split_pending_key_deletes(pending, &HashSet::new(), &undoable, 200, true);
        delete.sort();
        assert_eq!(delete, ["deleted", "dropped-by-import"]);
        assert!(keep.is_empty());
    }

    #[tokio::test]
    async fn scheduled_reset_waits_for_a_vault_edit_and_keeps_both() {
        let dir = std::env::temp_dir().join(format!("ai-arsenal-test-{}", uuid::Uuid::new_v4()));
        let storage = AppStorage::new(dir.clone());
        let now = Utc::now();
        storage
            .save_manual_services(&[ManualService {
                reset_at: Some((now - ChronoDuration::hours(1)).to_rfc3339()),
                reset_cadence: Some("weekly".to_string()),
                auto_reset_enabled: true,
                ..make_service("flow", 5.0, 50.0)
            }])
            .unwrap();
        let state = Arc::new(AppState::new(storage.clone()));

        let edit_guard = state.write_lock.lock().await;
        let task_state = state.clone();
        let reset = tokio::spawn(async move { apply_due_manual_resets(&task_state, now).await });
        tokio::time::sleep(Duration::from_millis(30)).await;
        // An edit in progress: read, save, commit
        let mut edited = state.inner.lock().await.manual_services.clone();
        assert_eq!(edited[0].current_value, 5.0, "reset must wait for the lock");
        edited[0].notes = "edited".to_string();
        storage.save_manual_services(&edited).unwrap();
        state.inner.lock().await.manual_services = edited;
        drop(edit_guard);
        reset.await.unwrap();

        let (on_disk, _) = storage.load_manual_services();
        let in_memory = state.inner.lock().await.manual_services.clone();
        for services in [on_disk, in_memory] {
            assert_eq!(services[0].notes, "edited");
            assert_eq!(services[0].current_value, 50.0);
        }
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn unknown_reading_is_left_out_of_the_tray_and_reminders() {
        let reset = (Utc::now() + ChronoDuration::hours(5)).to_rfc3339();
        let mut provider =
            make_provider("antigravity", "Antigravity", "gemini-weekly", "weekly", 0.0, Some(reset));
        provider.groups[0].buckets[0].unknown = true;
        assert_eq!(lowest_bucket_in(&[provider.clone()], None), None);
        let (fraction, _, _) = find_tray_metric(&[provider.clone()], "gemini-weekly", &[], false);
        assert_eq!(fraction, None);
        assert!(collect_expiring_quotas(&[provider], &AppSettings::default(), Utc::now()).is_empty());
    }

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
                    unknown: false,
                    stale: false,
                    is_long_window: QuotaBucket::classify_long_window(window, if window == "weekly" { "Weekly Limit Remaining" } else { "Five Hour Limit Remaining" }),
                }],
            }],
            metrics: Vec::new(),
            daily_activity: Vec::new(),
            last_ok_at: None,
            token_usage: None,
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
            reset_cadence: None,
            next_reset_at: None,
            auto_reset_enabled: false,
            api_provider: None,
            has_api_key: false,
            last_sync_error: None,
            last_synced_at: None,
            currency: None,
            reset_anchor_day: None,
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
            reset_cadence: None,
            next_reset_at: None,
            auto_reset_enabled: false,
            api_provider: None,
            has_api_key: false,
            last_sync_error: None,
            last_synced_at: None,
            currency: None,
            reset_anchor_day: None,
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

    #[test]
    fn snooze_and_provider_ordering_work_as_expected() {
        let now = Utc::now();
        let snoozed_settings = AppSettings {
            snooze_until: Some((now + ChronoDuration::hours(2)).to_rfc3339()),
            ..AppSettings::default()
        };
        assert!(is_snoozed(&snoozed_settings, now));
        assert!(is_alert_silenced(&snoozed_settings, now));

        let expired_snooze = AppSettings {
            snooze_until: Some((now - ChronoDuration::minutes(5)).to_rfc3339()),
            ..AppSettings::default()
        };
        assert!(!is_snoozed(&expired_snooze, now));

        let providers = vec![
            make_provider("antigravity", "Antigravity", "g-5h", "5h", 0.9, None),
            make_provider("codex", "OpenAI Codex", "c-5h", "5h", 0.8, None),
            make_provider("claude", "Claude Code", "l-5h", "5h", 0.7, None),
        ];
        let cfg = AppSettings {
            hidden_providers: vec!["codex".to_string()],
            provider_order: vec![
                "claude".to_string(),
                "antigravity".to_string(),
                "codex".to_string(),
            ],
            ..AppSettings::default()
        };
        let ordered = order_and_filter_providers(providers, &cfg);
        assert_eq!(ordered.len(), 2);
        assert_eq!(ordered[0].id, "claude");
        assert_eq!(ordered[1].id, "antigravity");
    }

    #[test]
    fn manual_service_auto_resets_and_advances_cadence() {
        let now = Utc::now();
        let mut services = vec![ManualService {
            id: "svc-1".to_string(),
            name: "Cursor".to_string(),
            subtitle: "Pro".to_string(),
            icon_key: "terminal".to_string(),
            accent_color: "#06b6d4".to_string(),
            unit: "requests".to_string(),
            display_mode: "remaining".to_string(),
            current_value: 45.0,
            max_value: 500.0,
            reset_label: Some("Weekly".to_string()),
            reset_at: None,
            remind_before_reset: true,
            reminder_lead_hours: 24,
            dashboard_url: None,
            stale_checkin_days: None,
            auto_renew_prompt: true,
            spent_this_month: 0.0,
            spent_month_key: None,
            reset_cadence: Some("weekly".to_string()),
            next_reset_at: Some((now - ChronoDuration::minutes(10)).to_rfc3339()),
            auto_reset_enabled: true,
            api_provider: None,
            has_api_key: false,
            last_sync_error: None,
            last_synced_at: None,
            currency: None,
            reset_anchor_day: None,
            notes: String::new(),
            alert_below_pct: Some(20),
            updated_at: (now - ChronoDuration::days(1)).to_rfc3339(),
        }];

        let changed = process_manual_service_resets(&mut services, now);
        assert!(changed);
        assert!((services[0].current_value - 500.0).abs() < 0.001);
        let next_dt = DateTime::parse_from_rfc3339(services[0].next_reset_at.as_deref().unwrap())
            .unwrap()
            .with_timezone(&Utc);
        assert!(next_dt > now);
        assert_eq!(services[0].reset_at, services[0].next_reset_at);

        // Also verify preset-style `reset_at` (with `next_reset_at: None`) auto-refills & syncs
        let mut preset_services = vec![ManualService {
            id: "flow-preset".to_string(),
            reset_at: Some((now - ChronoDuration::minutes(5)).to_rfc3339()),
            next_reset_at: None,
            current_value: 100.0,
            max_value: 1000.0,
            reset_cadence: Some("monthly".to_string()),
            auto_reset_enabled: true,
            ..services[0].clone()
        }];
        assert!(process_manual_service_resets(&mut preset_services, now));
        assert!((preset_services[0].current_value - 1000.0).abs() < 0.001);
        assert!(preset_services[0].reset_at.is_some());
        assert_eq!(preset_services[0].reset_at, preset_services[0].next_reset_at);
    }

    #[test]
    fn is_in_quiet_hours_handles_normal_and_overnight_ranges() {
        let local_14 = Local.with_ymd_and_hms(2026, 6, 15, 14, 0, 0).unwrap().with_timezone(&Utc);
        let local_02 = Local.with_ymd_and_hms(2026, 6, 15, 2, 0, 0).unwrap().with_timezone(&Utc);
        let local_23 = Local.with_ymd_and_hms(2026, 6, 15, 23, 0, 0).unwrap().with_timezone(&Utc);

        let mut cfg = AppSettings {
            quiet_hours_enabled: true,
            quiet_hours_start: 23,
            quiet_hours_end: 8,
            ..AppSettings::default()
        };
        assert!(!is_in_quiet_hours(&cfg, local_14));
        assert!(is_in_quiet_hours(&cfg, local_02));
        assert!(is_in_quiet_hours(&cfg, local_23));

        // Daytime range 12..16
        cfg.quiet_hours_start = 12;
        cfg.quiet_hours_end = 16;
        assert!(is_in_quiet_hours(&cfg, local_14));
        assert!(!is_in_quiet_hours(&cfg, local_02));

        // Equal start/end means quiet hours are effectively off
        cfg.quiet_hours_start = 14;
        cfg.quiet_hours_end = 14;
        assert!(!is_in_quiet_hours(&cfg, local_14));
    }

    #[test]
    fn stale_claude_reading_is_excluded_from_tray_and_reminders() {
        let reset = (Utc::now() + ChronoDuration::hours(5)).to_rfc3339();
        let mut provider =
            make_provider("claude", "Claude Code", "claude-weekly", "weekly", 0.75, Some(reset));
        provider.groups[0].buckets[0].stale = true;
        assert_eq!(lowest_bucket_in(std::slice::from_ref(&provider), None), None);
        let (frac, _, _) =
            find_tray_metric(std::slice::from_ref(&provider), "claude-weekly", &[], false);
        assert_eq!(frac, None);
        assert!(collect_expiring_quotas(&[provider], &AppSettings::default(), Utc::now()).is_empty());
    }

    #[test]
    fn find_tray_metric_resolves_dynamic_api_balance_providers() {
        let coding = make_provider("antigravity", "Antigravity", "gemini-5h", "5h", 0.90, None);
        let deepseek = make_provider(
            "deepseek-api",
            "DeepSeek API",
            "deepseek-balance",
            "prepaid",
            0.35,
            None,
        );
        let providers = [coding, deepseek];
        let (frac, _, _) = find_tray_metric(&providers, "lowest_deepseek-api", &[], false);
        assert!((frac.unwrap() - 0.35).abs() < 0.001);
    }

    #[test]
    fn unchanged_balance_sync_reports_no_material_change() {
        let mut svc = make_service("or", 10.0, 20.0);
        assert!(apply_balance_reading(&mut svc, &reading(10.0, None), "t1".to_string()));
        // Identical reading after first sync should not require rewriting manual_services.json/.bak
        assert!(!apply_balance_reading(&mut svc, &reading(10.0, None), "t2".to_string()));
        // Balance drop IS a material change
        assert!(apply_balance_reading(&mut svc, &reading(8.5, None), "t3".to_string()));
    }
}
