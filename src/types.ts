export type ThemeMode =
  | "obsidian"
  | "midnight"
  | "glass"
  | "cyber"
  | "light"
  | "system";
export type NotificationSoundStyle = "chime" | "ping" | "radar" | "system";
export type MenuBarDisplayMode = "icon_only" | "lowest_pct" | "multi_summary";
export type WindowHeightPreset = "compact" | "standard" | "tall";
export type ResetCadence = "daily" | "weekly" | "monthly";
export type ManualApiProvider = "openrouter" | "deepseek";

export interface QuotaBucket {
  id: string;
  name: string;
  description: string | null;
  window: string;
  remainingFraction: number;
  resetTime: string | null;
  expired: boolean;
  /** The provider reported this limit without a usable number. */
  unknown?: boolean;
  /** Reading is older than the freshness cutoff (shown on screen, excluded from alerts/tray). */
  stale?: boolean;
  /** Backend classification of whether this bucket is a long reset cycle (>= 24h). */
  isLongWindow?: boolean;
}

export interface ProviderMeta {
  id: string;
  name: string;
  shortName: string;
  kind: "cli" | "api_balance" | string;
  cliInstallHint: string | null;
  supportsHide: boolean;
  supportsRefresh: boolean;
  supportsMute: boolean;
  supportsCliSettings: boolean;
}

export interface QuotaGroup {
  id: string;
  name: string;
  description: string | null;
  buckets: QuotaBucket[];
}

export interface ProviderMetric {
  label: string;
  value: string;
}

export interface DailyActivityPoint {
  label: string;
  date: string;
  tokens: number;
  turns: number;
}

export interface ProviderSnapshot {
  id: string;
  name: string;
  kind: string;
  status: "ok" | "error" | "loading" | string;
  badge: string | null;
  sourceLabel: string | null;
  error: string | null;
  description: string | null;
  accentColor: string;
  groups: QuotaGroup[];
  metrics: ProviderMetric[];
  dailyActivity: DailyActivityPoint[];
  updatedAt: string;
  /** When the shown reading was fetched; older than `updatedAt` while the provider fails. */
  lastOkAt?: string | null;
  tokenUsage?: TokenUsage | null;
}

export type ManualUnit = "percent" | "credits" | "usd" | "requests";
export type ManualDisplayMode = "remaining" | "used";

export interface ManualService {
  id: string;
  name: string;
  subtitle: string;
  iconKey: string;
  accentColor: string;
  unit: ManualUnit;
  displayMode: ManualDisplayMode;
  currentValue: number;
  maxValue: number;
  resetLabel: string | null;
  resetAt: string | null;
  remindBeforeReset: boolean;
  reminderLeadHours: number;
  dashboardUrl: string | null;
  staleCheckinDays: number | null;
  autoRenewPrompt: boolean;
  spentThisMonth: number;
  spentMonthKey: string | null;
  resetCadence?: ResetCadence | null;
  nextResetAt?: string | null;
  autoResetEnabled?: boolean;
  apiProvider?: ManualApiProvider | null;
  hasApiKey?: boolean;
  lastSyncError?: string | null;
  lastSyncedAt?: string | null;
  /** ISO currency of a synced balance; empty means USD. */
  currency?: string | null;
  resetAnchorDay?: number | null;
  notes: string;
  alertBelowPct: number | null;
  updatedAt: string;
}

export interface ManualServiceInput {
  id?: string | null;
  name: string;
  subtitle: string;
  iconKey: string;
  accentColor: string;
  unit: ManualUnit;
  displayMode: ManualDisplayMode;
  currentValue: number;
  maxValue: number;
  resetLabel: string | null;
  resetAt: string | null;
  remindBeforeReset: boolean;
  reminderLeadHours: number;
  dashboardUrl: string | null;
  staleCheckinDays: number | null;
  autoRenewPrompt: boolean;
  resetSpentThisMonth?: boolean;
  resetCadence?: ResetCadence | null;
  nextResetAt?: string | null;
  autoResetEnabled?: boolean;
  apiProvider?: ManualApiProvider | null;
  /** Day of month for monthly resets (31 = month end). Empty derives it from the date. */
  resetAnchorDay?: number | null;
  notes: string;
  alertBelowPct: number | null;
}

export interface BurnRateStats {
  bucketId: string;
  percentPerHour: number;
  estimatedHoursLeft: number | null;
  sparkline: number[];
  /** Epoch ms of each `sparkline` point. */
  sparklineTs?: number[];
  sampleCount: number;
}

export interface ExpiringQuotaInfo {
  providerId: string;
  providerName: string;
  groupName: string;
  bucketId: string;
  bucketName: string;
  remainingPct: number;
  resetTime: string;
  secsUntilReset: number;
  milestoneHour: number;
  muted?: boolean;
}

export interface AppSettings {
  pollIntervalSecs: number;
  notificationsEnabled: boolean;
  notificationSoundEnabled: boolean;
  notificationSoundStyle: NotificationSoundStyle;
  notificationSoundVolume: number;
  resetRemindersEnabled: boolean;
  resetReminderMinRemainingPct: number;
  quietHoursEnabled: boolean;
  quietHoursStart: number;
  quietHoursEnd: number;
  snoozeUntil: string | null;
  warnThresholdPct: number;
  criticalThresholdPct: number;
  trayMetric: string;
  menuBarDisplayMode: MenuBarDisplayMode;
  windowHeightPreset: WindowHeightPreset;
  smartPollingEnabled: boolean;
  /** Notify when a limit that ran low has reset. */
  quotaBackAlertsEnabled: boolean;
  mutedProviders: string[];
  /** Bucket id (or `manual:<id>`) to the epoch second of the one reset it is muted for. */
  mutedResetCycles: Record<string, number>;
  hiddenProviders: string[];
  providerOrder: string[];
  pinWindow: boolean;
  theme: ThemeMode;
  globalShortcut: string | null;
  agyPathOverride: string | null;
  codexPathOverride: string | null;
  deepseekApiKey: string | null;
  openrouterApiKey: string | null;
  windowsAcrylic: boolean;
}

export interface PathValidationResult {
  exists: boolean;
  executable: boolean;
  resolvedPath: string;
}

export interface CliDiagnostic {
  id: string;
  label: string;
  found: boolean;
  resolvedPath: string | null;
}

export interface DashboardPayload {
  revision: number;
  providers: ProviderSnapshot[];
  manualServices: ManualService[];
  burnRates: BurnRateStats[];
  expiringQuotas: ExpiringQuotaInfo[];
  cliDiagnostics: CliDiagnostic[];
  settings: AppSettings;
  autostartEnabled: boolean;
  claudeBridgeInstalled: boolean;
  supportsWindowsAcrylic?: boolean;
  uses24hClock?: boolean | null;
  hasDeepseekApiKey?: boolean;
  hasOpenrouterApiKey?: boolean;
  notices?: string[];
  providerCatalog?: ProviderMeta[];
  notificationPermission?: string | null;
  lastPollAt: string | null;
}

/** What importing a backup would change. */
export interface BackupPreview {
  exportedAt: string | null;
  added: string[];
  removed: string[];
  changed: string[];
  unchangedCount: number;
  changedSettings: string[];
}

export interface TokenTotals {
  input: number;
  output: number;
  cacheWrite: number;
  cacheRead: number;
}

export interface TokenUsage {
  fiveHour: TokenTotals;
  sevenDay: TokenTotals;
}

export interface HistoryPoint {
  ts: number;
  remainingFraction: number;
}
