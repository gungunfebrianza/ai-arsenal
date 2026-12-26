export type ThemeMode =
  | "obsidian"
  | "midnight"
  | "glass"
  | "cyber"
  | "light"
  | "system";
export type NotificationSoundStyle = "chime" | "ping" | "radar" | "system";

export interface QuotaBucket {
  id: string;
  name: string;
  description: string | null;
  window: string;
  remainingFraction: number;
  resetTime: string | null;
  expired: boolean;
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
  notes: string;
  alertBelowPct: number | null;
}

export interface BurnRateStats {
  bucketId: string;
  percentPerHour: number;
  estimatedHoursLeft: number | null;
  sparkline: number[];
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
}

export interface AppSettings {
  pollIntervalSecs: number;
  notificationsEnabled: boolean;
  notificationSoundEnabled: boolean;
  notificationSoundStyle: NotificationSoundStyle;
  notificationSoundVolume: number;
  resetRemindersEnabled: boolean;
  resetReminderMinRemainingPct: number;
  warnThresholdPct: number;
  criticalThresholdPct: number;
  trayMetric: string;
  pinWindow: boolean;
  theme: ThemeMode;
  globalShortcut: string | null;
  agyPathOverride: string | null;
  codexPathOverride: string | null;
  deepseekApiKey: string | null;
  openrouterApiKey: string | null;
  windowsAcrylic: boolean;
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
  lastPollAt: string | null;
}
