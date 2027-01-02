use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct QuotaBucket {
    pub id: String,
    pub name: String,
    pub description: Option<String>,
    pub window: String,
    pub remaining_fraction: f64,
    pub reset_time: Option<String>,
    #[serde(default)]
    pub expired: bool,
    /// The provider reported this limit without a usable reading. Never treated as 0%.
    #[serde(default)]
    pub unknown: bool,
    /// Reading is older than the freshness cutoff (e.g. stale Claude telemetry). Still
    /// shown on screen with an age badge, but excluded from alerts, reminders and tray.
    #[serde(default)]
    pub stale: bool,
    /// Single-source classification of whether this bucket is a long reset cycle (>= 24h)
    /// eligible for reset reminders and per-cycle muting (EXT-004).
    #[serde(default)]
    pub is_long_window: bool,
}

impl QuotaBucket {
    /// Whether `remaining_fraction` is a real, displayable reading.
    pub fn has_reading(&self) -> bool {
        !self.expired && !self.unknown
    }

    /// Whether `remaining_fraction` is both real and fresh enough to drive alerts/tray (EXT-027).
    pub fn has_fresh_reading(&self) -> bool {
        self.has_reading() && !self.stale
    }

    /// Single-source classification of long-cycle quota buckets (weekly, monthly, >= 24h).
    pub fn classify_long_window(window: &str, name: &str) -> bool {
        let w = window.trim().to_ascii_lowercase();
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
        let name_lower = name.to_ascii_lowercase();
        name_lower.contains("week")
            || name_lower.contains("month")
            || name_lower.contains("7-day")
            || name_lower.contains("7 day")
    }
}

/// Authoritative provider metadata & capability flags sent to the UI (EXT-005, EXT-038).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ProviderMeta {
    pub id: String,
    pub name: String,
    pub short_name: String,
    /// `"cli"` for local CLI agents, `"api_balance"` for optional prepaid balance cards.
    pub kind: String,
    pub cli_install_hint: Option<String>,
    pub supports_hide: bool,
    pub supports_refresh: bool,
    pub supports_mute: bool,
    pub supports_cli_settings: bool,
}

pub fn default_provider_catalog() -> Vec<ProviderMeta> {
    vec![
        ProviderMeta {
            id: "antigravity".to_string(),
            name: "Antigravity".to_string(),
            short_name: "AGY".to_string(),
            kind: "cli".to_string(),
            cli_install_hint: Some("agy auth login && agy usage --json".to_string()),
            supports_hide: true,
            supports_refresh: true,
            supports_mute: true,
            supports_cli_settings: true,
        },
        ProviderMeta {
            id: "codex".to_string(),
            name: "OpenAI Codex".to_string(),
            short_name: "Codex".to_string(),
            kind: "cli".to_string(),
            cli_install_hint: Some("codex login".to_string()),
            supports_hide: true,
            supports_refresh: true,
            supports_mute: true,
            supports_cli_settings: true,
        },
        ProviderMeta {
            id: "claude".to_string(),
            name: "Claude Code".to_string(),
            short_name: "Claude".to_string(),
            kind: "cli".to_string(),
            cli_install_hint: Some("claude".to_string()),
            supports_hide: true,
            supports_refresh: true,
            supports_mute: true,
            supports_cli_settings: true,
        },
        ProviderMeta {
            id: "deepseek-api".to_string(),
            name: "DeepSeek API".to_string(),
            short_name: "DeepSeek".to_string(),
            kind: "api_balance".to_string(),
            cli_install_hint: None,
            supports_hide: true,
            supports_refresh: true,
            supports_mute: false,
            supports_cli_settings: false,
        },
        ProviderMeta {
            id: "openrouter-api".to_string(),
            name: "OpenRouter".to_string(),
            short_name: "OpenRouter".to_string(),
            kind: "api_balance".to_string(),
            cli_install_hint: None,
            supports_hide: true,
            supports_refresh: true,
            supports_mute: false,
            supports_cli_settings: false,
        },
    ]
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct QuotaGroup {
    pub id: String,
    pub name: String,
    pub description: Option<String>,
    pub buckets: Vec<QuotaBucket>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProviderMetric {
    pub label: String,
    pub value: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DailyActivityPoint {
    pub label: String,
    pub date: String,
    pub tokens: u64,
    pub turns: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProviderSnapshot {
    pub id: String,
    pub name: String,
    pub kind: String,
    pub status: String, // "ok" | "error" | "loading"
    pub badge: Option<String>,
    pub source_label: Option<String>,
    pub error: Option<String>,
    pub description: Option<String>,
    pub accent_color: String,
    pub groups: Vec<QuotaGroup>,
    pub metrics: Vec<ProviderMetric>,
    #[serde(default)]
    pub daily_activity: Vec<DailyActivityPoint>,
    pub updated_at: String,
    /// When the shown reading was last fetched successfully. Older than `updated_at` while
    /// the provider is failing and its last good reading is kept on screen.
    #[serde(default)]
    pub last_ok_at: Option<String>,
    #[serde(default)]
    pub token_usage: Option<TokenUsage>,
}

fn default_reminder_lead_hours() -> u8 {
    24
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ManualService {
    pub id: String,
    pub name: String,
    pub subtitle: String,
    pub icon_key: String,
    pub accent_color: String,
    pub unit: String,         // "percent" | "credits" | "usd" | "requests"
    pub display_mode: String, // "remaining" | "used"
    pub current_value: f64,
    pub max_value: f64,
    pub reset_label: Option<String>,
    #[serde(default)]
    pub reset_at: Option<String>,
    #[serde(default = "default_true")]
    pub remind_before_reset: bool,
    #[serde(default = "default_reminder_lead_hours")]
    pub reminder_lead_hours: u8,
    #[serde(default)]
    pub dashboard_url: Option<String>,
    #[serde(default)]
    pub stale_checkin_days: Option<u16>,
    #[serde(default = "default_true")]
    pub auto_renew_prompt: bool,
    #[serde(default)]
    pub spent_this_month: f64,
    #[serde(default)]
    pub spent_month_key: Option<String>,
    #[serde(default)]
    pub reset_cadence: Option<String>, // "daily" | "weekly" | "monthly"
    #[serde(default)]
    pub next_reset_at: Option<String>,
    #[serde(default)]
    pub auto_reset_enabled: bool,
    #[serde(default)]
    pub api_provider: Option<String>, // "openrouter" | "deepseek"
    #[serde(default)]
    pub has_api_key: bool,
    #[serde(default)]
    pub last_sync_error: Option<String>,
    /// Set after the first successful API sync, so a later drop can count as spend.
    #[serde(default)]
    pub last_synced_at: Option<String>,
    /// ISO currency of a synced balance. `None` means USD.
    #[serde(default)]
    pub currency: Option<String>,
    /// Day of month a monthly reset belongs to (31 = month end), so short months don't shift it.
    #[serde(default)]
    pub reset_anchor_day: Option<u32>,
    pub notes: String,
    #[serde(default)]
    pub alert_below_pct: Option<u32>,
    pub updated_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ManualServiceInput {
    pub id: Option<String>,
    pub name: String,
    pub subtitle: String,
    pub icon_key: String,
    pub accent_color: String,
    pub unit: String,
    pub display_mode: String,
    pub current_value: f64,
    pub max_value: f64,
    pub reset_label: Option<String>,
    #[serde(default)]
    pub reset_at: Option<String>,
    #[serde(default = "default_true")]
    pub remind_before_reset: bool,
    #[serde(default = "default_reminder_lead_hours")]
    pub reminder_lead_hours: u8,
    #[serde(default)]
    pub dashboard_url: Option<String>,
    #[serde(default)]
    pub stale_checkin_days: Option<u16>,
    #[serde(default = "default_true")]
    pub auto_renew_prompt: bool,
    #[serde(default)]
    pub reset_spent_this_month: bool,
    #[serde(default)]
    pub reset_cadence: Option<String>,
    #[serde(default)]
    pub next_reset_at: Option<String>,
    #[serde(default)]
    pub auto_reset_enabled: bool,
    #[serde(default)]
    pub api_provider: Option<String>,
    #[serde(default)]
    pub reset_anchor_day: Option<u32>,
    pub notes: String,
    #[serde(default)]
    pub alert_below_pct: Option<u32>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HistorySample {
    pub timestamp: String,
    #[serde(default)]
    pub ts_ms: i64,
    pub bucket_id: String,
    pub remaining_fraction: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BurnRateStats {
    pub bucket_id: String,
    pub percent_per_hour: f64,
    pub estimated_hours_left: Option<f64>,
    pub sparkline: Vec<f64>,
    /// Epoch milliseconds of each `sparkline` point
    #[serde(default)]
    pub sparkline_ts: Vec<i64>,
    pub sample_count: usize,
}

fn default_theme() -> String {
    "obsidian".to_string()
}

fn default_global_shortcut() -> Option<String> {
    Some("Ctrl+Shift+A".to_string())
}

fn default_true() -> bool {
    true
}

fn default_sound_style() -> String {
    "chime".to_string()
}

fn default_sound_volume() -> u8 {
    75
}

fn default_reset_reminder_min_pct() -> u32 {
    1
}

fn default_provider_order() -> Vec<String> {
    vec![
        "antigravity".to_string(),
        "codex".to_string(),
        "claude".to_string(),
    ]
}

fn default_quiet_hours_start() -> u8 {
    23
}

fn default_quiet_hours_end() -> u8 {
    8
}

fn default_menu_bar_display_mode() -> String {
    // Both have a top bar with room for text beside the icon
    #[cfg(any(target_os = "macos", target_os = "linux"))]
    {
        "lowest_pct".to_string()
    }
    #[cfg(not(any(target_os = "macos", target_os = "linux")))]
    {
        "icon_only".to_string()
    }
}

fn default_window_height_preset() -> String {
    "standard".to_string()
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ResetReminderState {
    pub reset_epoch_secs: i64,
    pub last_milestone_hour: u8,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ExpiringQuotaInfo {
    pub provider_id: String,
    pub provider_name: String,
    pub group_name: String,
    pub bucket_id: String,
    pub bucket_name: String,
    pub remaining_pct: u32,
    pub reset_time: String,
    pub secs_until_reset: i64,
    pub milestone_hour: u8,
    /// Shown in the app, but sends no reminders
    #[serde(default)]
    pub muted: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AppSettings {
    pub poll_interval_secs: u64,
    pub notifications_enabled: bool,
    #[serde(default = "default_true")]
    pub notification_sound_enabled: bool,
    #[serde(default = "default_sound_style")]
    pub notification_sound_style: String, // "chime" | "ping" | "radar" | "system"
    #[serde(default = "default_sound_volume")]
    pub notification_sound_volume: u8,
    #[serde(default = "default_true")]
    pub reset_reminders_enabled: bool,
    #[serde(default = "default_reset_reminder_min_pct")]
    pub reset_reminder_min_remaining_pct: u32,
    #[serde(default)]
    pub quiet_hours_enabled: bool,
    #[serde(default = "default_quiet_hours_start")]
    pub quiet_hours_start: u8,
    #[serde(default = "default_quiet_hours_end")]
    pub quiet_hours_end: u8,
    #[serde(default)]
    pub snooze_until: Option<String>,
    pub warn_threshold_pct: u32,
    pub critical_threshold_pct: u32,
    pub tray_metric: String,
    #[serde(default = "default_menu_bar_display_mode")]
    pub menu_bar_display_mode: String, // "icon_only" | "lowest_pct" | "multi_summary"
    #[serde(default = "default_window_height_preset")]
    pub window_height_preset: String, // "compact" | "standard" | "tall"
    #[serde(default = "default_true")]
    pub smart_polling_enabled: bool,
    /// Notify when a limit that ran low has reset
    #[serde(default = "default_true")]
    pub quota_back_alerts_enabled: bool,
    /// Live providers that never send low-quota or reset alerts
    #[serde(default)]
    pub muted_providers: Vec<String>,
    /// Bucket id (or `manual:<id>`) to the epoch second of the one reset it is muted for
    #[serde(default)]
    pub muted_reset_cycles: BTreeMap<String, i64>,
    #[serde(default)]
    pub hidden_providers: Vec<String>,
    #[serde(default = "default_provider_order")]
    pub provider_order: Vec<String>,
    pub pin_window: bool,
    #[serde(default = "default_theme")]
    pub theme: String, // "obsidian" | "midnight" | "glass" | "cyber" | "light" | "system"
    #[serde(default = "default_global_shortcut")]
    pub global_shortcut: Option<String>,
    pub agy_path_override: Option<String>,
    #[serde(default)]
    pub codex_path_override: Option<String>,
    #[serde(default)]
    pub deepseek_api_key: Option<String>,
    #[serde(default)]
    pub openrouter_api_key: Option<String>,
    #[serde(default)]
    pub windows_acrylic: bool,
}

impl Default for AppSettings {
    fn default() -> Self {
        Self {
            poll_interval_secs: 60,
            notifications_enabled: true,
            notification_sound_enabled: default_true(),
            notification_sound_style: default_sound_style(),
            notification_sound_volume: default_sound_volume(),
            reset_reminders_enabled: default_true(),
            reset_reminder_min_remaining_pct: default_reset_reminder_min_pct(),
            quiet_hours_enabled: false,
            quiet_hours_start: default_quiet_hours_start(),
            quiet_hours_end: default_quiet_hours_end(),
            snooze_until: None,
            warn_threshold_pct: 20,
            critical_threshold_pct: 10,
            tray_metric: "lowest_all".to_string(),
            menu_bar_display_mode: default_menu_bar_display_mode(),
            window_height_preset: default_window_height_preset(),
            smart_polling_enabled: true,
            quota_back_alerts_enabled: true,
            muted_providers: Vec::new(),
            muted_reset_cycles: BTreeMap::new(),
            hidden_providers: Vec::new(),
            provider_order: default_provider_order(),
            pin_window: false,
            theme: default_theme(),
            global_shortcut: default_global_shortcut(),
            agy_path_override: None,
            codex_path_override: None,
            deepseek_api_key: None,
            openrouter_api_key: None,
            windows_acrylic: false,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CachedSnapshotFile {
    pub providers: Vec<ProviderSnapshot>,
    pub last_poll_at: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PathValidationResult {
    pub exists: bool,
    pub executable: bool,
    pub resolved_path: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BackupPayload {
    pub version: u32,
    pub exported_at: String,
    pub settings: AppSettings,
    pub manual_services: Vec<ManualService>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CliDiagnostic {
    pub id: String,
    pub label: String,
    pub found: bool,
    pub resolved_path: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DashboardPayload {
    #[serde(default)]
    pub revision: u64,
    pub providers: Vec<ProviderSnapshot>,
    pub manual_services: Vec<ManualService>,
    pub burn_rates: Vec<BurnRateStats>,
    pub expiring_quotas: Vec<ExpiringQuotaInfo>,
    #[serde(default)]
    pub cli_diagnostics: Vec<CliDiagnostic>,
    pub settings: AppSettings,
    pub autostart_enabled: bool,
    pub claude_bridge_installed: bool,
    #[serde(default)]
    pub supports_windows_acrylic: bool,
    /// The desktop's own clock setting, where it differs from the web view's locale default.
    #[serde(default)]
    pub uses_24h_clock: Option<bool>,
    #[serde(default)]
    pub has_deepseek_api_key: bool,
    #[serde(default)]
    pub has_openrouter_api_key: bool,
    /// Problems found while loading saved data, shown once per launch until dismissed.
    #[serde(default)]
    pub notices: Vec<String>,
    /// Authoritative metadata & capability flags for known providers (EXT-005, EXT-038).
    #[serde(default = "default_provider_catalog")]
    pub provider_catalog: Vec<ProviderMeta>,
    /// OS notification permission status when queryable (`"granted"`, `"denied"`, `"prompt"`).
    #[serde(default)]
    pub notification_permission: Option<String>,
    pub last_poll_at: Option<String>,
}

/// What importing a backup would change, shown before anything is written.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BackupPreview {
    pub exported_at: Option<String>,
    pub added: Vec<String>,
    pub removed: Vec<String>,
    pub changed: Vec<String>,
    pub unchanged_count: usize,
    /// camelCase names of settings with a different value
    pub changed_settings: Vec<String>,
}

/// Tokens by kind. Cache reads are mostly the same context counted again on every turn, so
/// they are kept apart from the headline total.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TokenTotals {
    pub input: u64,
    pub output: u64,
    pub cache_write: u64,
    pub cache_read: u64,
}

impl TokenTotals {
    pub fn add(&mut self, other: &TokenTotals) {
        self.input = self.input.saturating_add(other.input);
        self.output = self.output.saturating_add(other.output);
        self.cache_write = self.cache_write.saturating_add(other.cache_write);
        self.cache_read = self.cache_read.saturating_add(other.cache_read);
    }

    pub fn without_cache_reads(&self) -> u64 {
        self.input
            .saturating_add(self.output)
            .saturating_add(self.cache_write)
    }
}

#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TokenUsage {
    pub five_hour: TokenTotals,
    pub seven_day: TokenTotals,
}

/// One point of a usage chart
#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct HistoryPoint {
    pub ts: i64,
    pub remaining_fraction: f64,
}
