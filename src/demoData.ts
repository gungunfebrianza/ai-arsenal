import type { DashboardPayload, HistoryPoint, ThemeMode } from "./types";

export function isBrowserDemoMode(): boolean {
  if (typeof window === "undefined") return false;
  const hasTauri = Boolean(
    (window as unknown as { __TAURI_INTERNALS__?: unknown })
      .__TAURI_INTERNALS__,
  );
  if (hasTauri) return false;
  return new URLSearchParams(window.location.search).get("demo") === "1";
}

const DEMO_TOKEN_USAGE = {
  fiveHour: {
    input: 18_400,
    output: 41_600,
    cacheWrite: 152_000,
    cacheRead: 9_300_000,
  },
  sevenDay: {
    input: 121_000,
    output: 318_000,
    cacheWrite: 1_161_000,
    cacheRead: 71_400_000,
  },
};

/** A saw-tooth history that drains and refills at each reset. */
export function createDemoHistory(
  bucketId: string,
  hours: number,
): HistoryPoint[] {
  const cycleHours = bucketId.includes("5h") ? 5 : 168;
  const steps = 120;
  const now = Date.now();
  return Array.from({ length: steps + 1 }, (_, i) => {
    const ago = hours * (1 - i / steps);
    const position = (((cycleHours * 0.4 - ago) % cycleHours) + cycleHours) % cycleHours;
    return {
      ts: now - ago * 3_600_000,
      remainingFraction: 1 - (position / cycleHours) * 0.8,
    };
  });
}

/** Demo data. `&offline=<provider id>` shows that provider failing after a good reading. */
export function createDemoPayload(): DashboardPayload {
  const payload = buildDemoPayload();
  const offlineId = new URLSearchParams(window.location.search).get("offline");
  const now = Date.now();
  return {
    ...payload,
    providers: payload.providers.map((p) =>
      p.id === offlineId
        ? {
            ...p,
            status: "error",
            badge: "OFFLINE",
            error: "Timed out waiting for the CLI to answer.",
            lastOkAt: new Date(now - 12 * 60_000).toISOString(),
          }
        : p,
    ),
    burnRates: payload.burnRates.map((b) => ({
      ...b,
      sparklineTs: b.sparkline.map(
        (_, i) => now - (b.sparkline.length - 1 - i) * 22 * 60_000,
      ),
    })),
  };
}

function buildDemoPayload(): DashboardPayload {
  const payload = buildDemoBase();
  return {
    ...payload,
    providers: payload.providers.map((p) =>
      p.id === "claude"
        ? {
            ...p,
            tokenUsage: DEMO_TOKEN_USAGE,
            // Keep the chart in line with totals that leave out cache reads
            dailyActivity: p.dailyActivity.map((day) => ({
              ...day,
              tokens: Math.round(day.tokens * 0.18),
            })),
          }
        : p,
    ),
  };
}

function buildDemoBase(): DashboardPayload {
  const now = Date.now();
  const params = new URLSearchParams(window.location.search);
  const themeParam = params.get("theme") as ThemeMode | null;
  const theme: ThemeMode =
    themeParam &&
    ["obsidian", "midnight", "glass", "cyber", "light", "system"].includes(themeParam)
      ? themeParam
      : "obsidian";

  const isoPlus = (mins: number) =>
    new Date(now + mins * 60_000).toISOString();
  const isoMinus = (secs: number) =>
    new Date(now - secs * 1000).toISOString();

  return {
    revision: 1,
    lastPollAt: isoMinus(14),
    autostartEnabled: true,
    claudeBridgeInstalled: true,
    settings: {
      pollIntervalSecs: 60,
      notificationsEnabled: true,
      notificationSoundEnabled: true,
      notificationSoundStyle: "chime",
      notificationSoundVolume: 75,
      resetRemindersEnabled: true,
      resetReminderMinRemainingPct: 1,
      quietHoursEnabled: false,
      quietHoursStart: 23,
      quietHoursEnd: 8,
      snoozeUntil: null,
      warnThresholdPct: 20,
      criticalThresholdPct: 10,
      trayMetric: "lowest_all",
      menuBarDisplayMode: "lowest_pct",
      windowHeightPreset: "standard",
      smartPollingEnabled: false,
      quotaBackAlertsEnabled: true,
      mutedProviders: [],
      mutedResetCycles: {},
      hiddenProviders: [],
      providerOrder: ["antigravity", "codex", "claude"],
      pinWindow: true,
      theme,
      globalShortcut: "Ctrl+Shift+A",
      agyPathOverride: null,
      codexPathOverride: null,
      deepseekApiKey: null,
      openrouterApiKey: null,
      windowsAcrylic: false,
    },
    expiringQuotas: [],
    cliDiagnostics: [
      {
        id: "antigravity",
        label: "Antigravity CLI (agy)",
        found: true,
        resolvedPath: "~/.local/bin/agy",
      },
      {
        id: "codex",
        label: "OpenAI Codex CLI (codex)",
        found: true,
        resolvedPath: "~/.local/bin/codex",
      },
      {
        id: "claude",
        label: "Claude Code (~/.claude)",
        found: true,
        resolvedPath: "~/.claude",
      },
    ],
    providers: [
      {
        id: "antigravity",
        name: "Antigravity",
        kind: "live",
        status: "ok",
        badge: "LIVE CLI",
        sourceLabel: "Official agy usage CLI",
        error: null,
        description: null,
        accentColor: "#10b981",
        metrics: [],
        dailyActivity: [],
        updatedAt: isoMinus(14),
        groups: [
          {
            id: "gemini-models",
            name: "Gemini Models",
            description:
              "Models within this group: Gemini Neon, Gemini Carbon, Gemini Helium, Orchestrator",
            buckets: [
              {
                id: "gemini-5h",
                name: "Five Hour Limit Remaining",
                description: null,
                window: "5h",
                remainingFraction: 0.84,
                resetTime: isoPlus(234),
                expired: false,
              },
              {
                id: "gemini-weekly",
                name: "Weekly Limit Remaining",
                description: null,
                window: "weekly",
                remainingFraction: 0.92,
                resetTime: isoPlus(3180),
                expired: false,
              },
            ],
          },
          {
            id: "partner-models",
            name: "Partner Models (via Antigravity)",
            description:
              "Models within this group: Claude Opus 5.5, Claude Sonnet 5.5",
            buckets: [
              {
                id: "3p-5h",
                name: "Five Hour Limit Remaining",
                description: null,
                window: "5h",
                remainingFraction: 0.96,
                resetTime: isoPlus(280),
                expired: false,
              },
            ],
          },
        ],
      },
      {
        id: "codex",
        name: "OpenAI Codex",
        kind: "live",
        status: "ok",
        badge: "CHATGPT PLUS",
        sourceLabel: "Persistent codex app-server RPC",
        error: null,
        description: null,
        accentColor: "#06b6d4",
        metrics: [
          { label: "Plan", value: "ChatGPT Plus" },
          { label: "Access", value: "Active" },
        ],
        dailyActivity: [],
        updatedAt: isoMinus(14),
        groups: [
          {
            id: "codex-group-codex",
            name: "Codex Quota",
            description: "Plan: ChatGPT Plus",
            buckets: [
              {
                id: "codex-5h",
                name: "Five Hour Limit Remaining",
                description: null,
                window: "5h",
                remainingFraction: 0.78,
                resetTime: isoPlus(192),
                expired: false,
              },
              {
                id: "codex-weekly",
                name: "Weekly Limit Remaining",
                description: null,
                window: "weekly",
                remainingFraction: 0.55,
                resetTime: isoPlus(6840),
                expired: false,
              },
            ],
          },
        ],
      },
      {
        id: "claude",
        name: "Claude Code",
        kind: "live",
        status: "ok",
        badge: "LIVE QUOTA",
        sourceLabel: "Statusline bridge + incremental logs",
        error: null,
        description: null,
        accentColor: "#f59e0b",
        metrics: [
          { label: "Active Model", value: "Claude Opus 4.6" },
          { label: "Context", value: "38%" },
          { label: "5h Tokens", value: "212.0K (29 turns)" },
          { label: "7d Tokens", value: "1.6M (184 turns)" },
        ],
        dailyActivity: [
          { label: "Sun", date: "2026-12-20", tokens: 620000, turns: 16 },
          { label: "Mon", date: "2026-12-21", tokens: 1480000, turns: 31 },
          { label: "Tue", date: "2026-12-22", tokens: 1920000, turns: 42 },
          { label: "Wed", date: "2026-12-23", tokens: 980000, turns: 22 },
          { label: "Thu", date: "2026-12-24", tokens: 2150000, turns: 46 },
          { label: "Fri", date: "2026-12-25", tokens: 1120000, turns: 19 },
          { label: "Today", date: "2026-12-26", tokens: 1410000, turns: 29 },
        ],
        updatedAt: isoMinus(14),
        groups: [
          {
            id: "claude-quota",
            name: "Anthropic Subscription Quota",
            description: "Live via statusline · 01:32 UTC",
            buckets: [
              {
                id: "claude-5h",
                name: "Five Hour Limit Remaining",
                description: null,
                window: "5h",
                remainingFraction: 0.68,
                resetTime: isoPlus(165),
                expired: false,
              },
              {
                id: "claude-weekly",
                name: "Weekly Limit Remaining",
                description: null,
                window: "weekly",
                remainingFraction: 0.44,
                resetTime: isoPlus(4220),
                expired: false,
              },
            ],
          },
        ],
      },
    ],
    burnRates: [
      {
        bucketId: "gemini-5h",
        percentPerHour: 4.8,
        estimatedHoursLeft: 17.5,
        sparkline: [1, 0.99, 0.97, 0.96, 0.95, 0.93, 0.91, 0.9, 0.88, 0.87, 0.86, 0.84],
        sampleCount: 42,
      },
      {
        bucketId: "gemini-weekly",
        percentPerHour: 1.2,
        estimatedHoursLeft: 76.0,
        sparkline: [1, 0.99, 0.99, 0.98, 0.97, 0.96, 0.95, 0.94, 0.93, 0.92],
        sampleCount: 42,
      },
      {
        bucketId: "3p-5h",
        percentPerHour: 0.8,
        estimatedHoursLeft: 120.0,
        sparkline: [1, 1, 1, 0.99, 0.99, 0.98, 0.98, 0.97, 0.96],
        sampleCount: 30,
      },
      {
        bucketId: "codex-5h",
        percentPerHour: 6.2,
        estimatedHoursLeft: 12.6,
        sparkline: [1, 0.98, 0.96, 0.93, 0.9, 0.88, 0.85, 0.83, 0.8, 0.78],
        sampleCount: 36,
      },
      {
        bucketId: "codex-weekly",
        percentPerHour: 2.1,
        estimatedHoursLeft: 26.2,
        sparkline: [0.72, 0.7, 0.68, 0.66, 0.64, 0.62, 0.6, 0.58, 0.56, 0.55],
        sampleCount: 36,
      },
      {
        bucketId: "claude-5h",
        percentPerHour: 9.4,
        estimatedHoursLeft: 7.2,
        sparkline: [1, 0.96, 0.92, 0.88, 0.84, 0.8, 0.76, 0.72, 0.68],
        sampleCount: 28,
      },
      {
        bucketId: "claude-weekly",
        percentPerHour: 2.8,
        estimatedHoursLeft: 15.7,
        sparkline: [0.64, 0.61, 0.58, 0.55, 0.52, 0.49, 0.46, 0.44],
        sampleCount: 28,
      },
    ],
    manualServices: [
      {
        id: "demo-flow",
        name: "Google Flow",
        subtitle: "Veo Video Credits",
        iconKey: "google-flow",
        accentColor: "#38bdf8",
        unit: "credits",
        displayMode: "remaining",
        currentValue: 680,
        maxValue: 1000,
        resetLabel: "Monthly credits",
        resetAt: isoPlus(11 * 60),
        remindBeforeReset: true,
        reminderLeadHours: 72,
        dashboardUrl: "https://labs.google/fx/tools/flow",
        staleCheckinDays: null,
        autoRenewPrompt: true,
        spentThisMonth: 320,
        spentMonthKey: "2026-12",
        notes: "Use unused Veo renders before monthly reset",
        alertBelowPct: 15,
        updatedAt: isoMinus(120),
      },
      {
        id: "demo-higgsfield",
        name: "Higgsfield AI",
        subtitle: "Cinema Video Credits",
        iconKey: "higgsfield",
        accentColor: "#f43f5e",
        unit: "credits",
        displayMode: "remaining",
        currentValue: 420,
        maxValue: 600,
        resetLabel: "Monthly credits",
        resetAt: isoPlus(5 * 24 * 60),
        remindBeforeReset: true,
        reminderLeadHours: 72,
        dashboardUrl: "https://higgsfield.ai",
        staleCheckinDays: null,
        autoRenewPrompt: true,
        spentThisMonth: 180,
        spentMonthKey: "2026-12",
        notes: "Motion control & cinema shots",
        alertBelowPct: 20,
        updatedAt: isoMinus(400),
      },
      {
        id: "demo-claude-api",
        name: "Claude API",
        subtitle: "Anthropic Balance",
        iconKey: "claude",
        accentColor: "#f59e0b",
        unit: "usd",
        displayMode: "remaining",
        currentValue: 24.5,
        maxValue: 50,
        resetLabel: "Prepaid balance",
        resetAt: null,
        remindBeforeReset: false,
        reminderLeadHours: 24,
        dashboardUrl: "https://console.anthropic.com/settings/billing",
        staleCheckinDays: 7,
        autoRenewPrompt: false,
        spentThisMonth: 25.5,
        spentMonthKey: "2026-12",
        notes: "",
        alertBelowPct: 20,
        updatedAt: isoMinus(640),
      },
      {
        id: "demo-openai-api",
        name: "OpenAI API",
        subtitle: "Prepaid API Balance",
        iconKey: "openai",
        accentColor: "#10b981",
        unit: "usd",
        displayMode: "remaining",
        currentValue: 18.75,
        maxValue: 30,
        resetLabel: "Prepaid balance",
        resetAt: null,
        remindBeforeReset: false,
        reminderLeadHours: 24,
        dashboardUrl: "https://platform.openai.com/settings/organization/billing/overview",
        staleCheckinDays: 7,
        autoRenewPrompt: false,
        spentThisMonth: 11.25,
        spentMonthKey: "2026-12",
        notes: "",
        alertBelowPct: 20,
        updatedAt: isoMinus(900),
      },
    ],
  };
}
