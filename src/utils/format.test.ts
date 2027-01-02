import { describe, expect, it } from "vitest";
import {
  DEFAULT_PROVIDER_CATALOG,
  DEFAULT_SETTINGS,
  computeDepletesBeforeReset,
  getProviderMeta,
  isLongResetWindow,
  isServiceExpiringSoon,
  setUse24hClock,
  usableReadings,
  buildFleetStatusReport,
  computeSafePacePctPerHr,
  formatCountdown,
  formatCountdownCompact,
  formatDateTime,
  formatHoursShort,
  formatRelativeTime,
  formatUnitDelta,
  formatUnitValue,
  getHealthColor,
  getHealthColorHex,
  hasReading,
  sparklineOffsets,
} from "./format";

describe("format utilities", () => {
  it("formats countdown across days, hours, minutes, and expired states", () => {
    const base = Date.parse("2026-12-26T00:00:00Z");
    expect(formatCountdown(null, base)).toBe("No active timer");
    expect(formatCountdown("2026-12-25T23:59:00Z", base)).toBe("Refreshing soon");
    expect(formatCountdown("2026-12-26T00:12:05Z", base)).toBe("12m 05s");
    expect(formatCountdown("2026-12-26T04:05:09Z", base)).toBe("4h 05m 09s");
    expect(formatCountdown("2026-12-28T03:20:00Z", base)).toBe("2d 3h 20m");

    expect(formatCountdownCompact("2026-12-26T11:42:10Z", base)).toBe("11h 42m");
    expect(formatCountdownCompact("2026-12-26T00:12:05Z", base)).toBe("12m");
    expect(formatCountdownCompact("2026-12-25T23:59:00Z", base)).toBe("now");
  });

  it("formats relative timestamps cleanly", () => {
    const base = Date.parse("2026-12-26T01:00:00Z");
    expect(formatRelativeTime(null, base)).toBe("Pending");
    expect(formatRelativeTime("2026-12-26T00:59:56Z", base)).toBe("Just now");
    expect(formatRelativeTime("2026-12-26T00:59:20Z", base)).toBe("40s ago");
    expect(formatRelativeTime("2026-12-26T00:45:00Z", base)).toBe("15m ago");
    expect(formatRelativeTime("2026-12-25T22:00:00Z", base)).toBe("3h ago");
  });

  it("formats burn-rate estimated hours remaining", () => {
    expect(formatHoursShort(0.5)).toBe("30m");
    expect(formatHoursShort(3.5)).toBe("3h 30m");
    expect(formatHoursShort(52)).toBe("2d 4h");
  });

  it("maps remaining ratios to health colors respecting thresholds", () => {
    // Defaults match AppSettings (warn=20%, crit=10%)
    expect(getHealthColor(0.85)).toBe("var(--emerald)");
    expect(getHealthColor(0.15)).toBe("var(--amber)");
    expect(getHealthColor(0.08)).toBe("var(--red)");

    // Custom thresholds: warn=30%, crit=15%
    expect(getHealthColorHex(0.35, 30, 15)).toBe("#10b981");
    expect(getHealthColorHex(0.25, 30, 15)).toBe("#f59e0b");
    expect(getHealthColorHex(0.15, 30, 15)).toBe("#ef4444");
  });

  it("classifies long reset windows, depletion, and expiring Vault cards consistently", () => {
    expect(
      isLongResetWindow({
        id: "b1",
        name: "Five Hour",
        description: null,
        window: "5h",
        remainingFraction: 0.5,
        resetTime: null,
        expired: false,
      }),
    ).toBe(false);
    expect(
      isLongResetWindow({
        id: "b2",
        name: "24h cap",
        description: null,
        window: "24h",
        remainingFraction: 0.5,
        resetTime: null,
        expired: false,
      }),
    ).toBe(true);
    expect(
      isLongResetWindow({
        id: "b3",
        name: "Backend override",
        description: null,
        window: "custom",
        remainingFraction: 0.5,
        resetTime: null,
        expired: false,
        isLongWindow: true,
      }),
    ).toBe(true);

    expect(computeDepletesBeforeReset(0.2, 10, 5)).toBe(true);
    expect(computeDepletesBeforeReset(0.2, 0.1, 5)).toBe(false);
    expect(computeDepletesBeforeReset(0.8, 5, 2)).toBe(false);

    const now = Date.parse("2027-01-02T12:00:00Z");
    const baseSvc = {
      id: "s1",
      name: "Flow",
      subtitle: "",
      iconKey: "film",
      accentColor: "#fff",
      unit: "credits" as const,
      displayMode: "remaining" as const,
      currentValue: 500,
      maxValue: 1000,
      resetLabel: null,
      resetAt: null,
      nextResetAt: "2027-01-03T06:00:00Z",
      remindBeforeReset: true,
      reminderLeadHours: 24,
      dashboardUrl: null,
      staleCheckinDays: null,
      autoRenewPrompt: true,
      spentThisMonth: 0,
      spentMonthKey: null,
      notes: "",
      alertBelowPct: 20,
      updatedAt: "2027-01-02T00:00:00Z",
    };
    expect(isServiceExpiringSoon(baseSvc, now)).toBe(true);
    expect(
      isServiceExpiringSoon({ ...baseSvc, nextResetAt: "2027-01-01T00:00:00Z" }, now),
    ).toBe(false);
    expect(getProviderMeta(DEFAULT_PROVIDER_CATALOG, "deepseek-api").supportsCliSettings).toBe(
      false,
    );
    expect(DEFAULT_SETTINGS.warnThresholdPct).toBe(20);
    expect(DEFAULT_SETTINGS.criticalThresholdPct).toBe(10);
  });

  it("computes safe burn pace until reset", () => {
    expect(computeSafePacePctPerHr(0.8, 4)).toBeCloseTo(20, 4);
    expect(computeSafePacePctPerHr(0.5, null)).toBeNull();
    expect(computeSafePacePctPerHr(0.5, 0)).toBeNull();
  });

  it("formats manual service values and deltas across all units", () => {
    expect(formatUnitValue(74.6, "percent")).toBe("75%");
    expect(formatUnitValue(14.5, "usd")).toBe("$14.50");
    expect(formatUnitValue(125, "usd")).toBe("$125");
    expect(formatUnitValue(1250, "credits")).toContain("cr");
    expect(formatUnitValue(420, "requests")).toContain("req");

    expect(formatUnitDelta(-10, "percent")).toBe("-10%");
    expect(formatUnitDelta(4.25, "usd")).toBe("+$4.25");
    expect(formatUnitDelta(-50, "credits")).toBe("-50");
  });

  it("builds a concise fleet status snapshot across live and manual services", () => {
    const base = Date.parse("2026-12-26T00:00:00Z");
    const report = buildFleetStatusReport(
      [
        {
          id: "codex",
          name: "OpenAI Codex",
          kind: "live",
          status: "ok",
          badge: "PLUS",
          sourceLabel: null,
          error: null,
          description: null,
          accentColor: "#06b6d4",
          groups: [
            {
              id: "g1",
              name: "Codex",
              description: null,
              buckets: [
                {
                  id: "codex-5h",
                  name: "5h",
                  description: null,
                  window: "5h",
                  remainingFraction: 0.85,
                  resetTime: "2026-12-26T03:00:00Z",
                  expired: false,
                },
              ],
            },
          ],
          metrics: [],
          dailyActivity: [],
          updatedAt: "2026-12-26T00:00:00Z",
        },
      ],
      [
        {
          id: "m1",
          name: "Cursor",
          subtitle: "Pro",
          iconKey: "terminal",
          accentColor: "#06b6d4",
          unit: "requests",
          displayMode: "remaining",
          currentValue: 420,
          maxValue: 500,
          resetLabel: "Monthly",
          resetAt: null,
          remindBeforeReset: false,
          reminderLeadHours: 24,
          dashboardUrl: null,
          staleCheckinDays: null,
          autoRenewPrompt: true,
          spentThisMonth: 0,
          spentMonthKey: null,
          notes: "",
          alertBelowPct: 20,
          updatedAt: "2026-12-26T00:00:00Z",
        },
      ],
      base,
    );
    expect(report).toContain("OpenAI Codex: 5h 85% (3h)");
    expect(report).toContain("My Arsenal: Cursor 420 req/500 req");
  });

  it("shows synced balances in their own currency", () => {
    expect(formatUnitValue(12.5, "usd")).toBe("$12.50");
    expect(formatUnitValue(12.5, "usd", "CNY")).toBe("¥12.50");
    expect(formatUnitDelta(-3, "usd", "CNY")).toBe("-¥3.00");
    expect(formatUnitValue(12, "credits", "CNY")).toBe("12 cr");
  });

  it("does not treat an unknown reading as a number", () => {
    const bucket = {
      id: "b",
      name: "5h",
      window: "5h",
      remainingFraction: 0,
      description: null,
      resetTime: null,
      expired: false,
    };
    expect(hasReading(bucket)).toBe(true);
    expect(hasReading({ ...bucket, unknown: true })).toBe(false);
    expect(hasReading({ ...bucket, expired: true })).toBe(false);
  });

  it("places sparkline points by time, with an even fallback", () => {
    expect(sparklineOffsets(3, [0, 10, 100])).toEqual([0, 0.1, 1]);
    expect(sparklineOffsets(3)).toEqual([0, 0.5, 1]);
    expect(sparklineOffsets(2, [5, 5])).toEqual([0, 1]);
    expect(sparklineOffsets(3, [1, 2])).toEqual([0, 0.5, 1]);
  });
});

describe("clock format", () => {
  it("follows the desktop's 12 or 24-hour setting", () => {
    const evening = new Date(2026, 11, 29, 21, 46);
    const time = { hour: "2-digit", minute: "2-digit" } as const;
    setUse24hClock(true);
    expect(formatDateTime(evening, time)).toBe("21:46");
    expect(formatDateTime(new Date(2026, 11, 29, 0, 5), time)).toBe("00:05");
    setUse24hClock(false);
    expect(formatDateTime(evening, time)).toMatch(/09:46/);
    setUse24hClock(null);
  });
});

describe("usableReadings", () => {
  const provider = (...pools: number[][]) =>
    ({
      groups: pools.map((pool) => ({
        buckets: pool.map((remainingFraction) => ({ remainingFraction })),
      })),
    }) as unknown as Parameters<typeof usableReadings>[0];
  const left = (...pools: number[][]) =>
    usableReadings(provider(...pools)).map((b) => b.remainingFraction);

  it("leaves out a used-up pool only while another pool still works", () => {
    expect(left([0.98, 0.68], [1, 0])).toEqual([0.98, 0.68]);
    expect(left([0.68], [0.04])).toEqual([0.68, 0.04]);
    expect(left([0, 1], [1, 0])).toEqual([0, 1, 1, 0]);
  });
});
