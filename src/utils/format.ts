import type {
  ManualService,
  ManualUnit,
  ProviderSnapshot,
  QuotaBucket,
} from "../types";

/** Whether `remainingFraction` is a real, current reading. */
export function hasReading(bucket: QuotaBucket): boolean {
  return !bucket.expired && !bucket.unknown;
}

/** A current reading of a real usage window, not a prepaid money balance. */
export function isUsageLimit(bucket: QuotaBucket): boolean {
  return hasReading(bucket) && bucket.window !== "prepaid";
}

/**
 * Current readings that say how much of a provider is left to use.
 *
 * A provider can have separate pools, such as Antigravity's Gemini and partner
 * models. A used-up pool is left out while another one still works; otherwise it
 * would hold the whole provider at 0% until its weekly reset.
 */
export function usableReadings(provider: ProviderSnapshot): QuotaBucket[] {
  const pools = provider.groups
    .map((g) => g.buckets.filter(hasReading))
    .filter((pool) => pool.length > 0);
  const working = pools.filter((pool) =>
    pool.every((b) => b.remainingFraction >= 0.005),
  );
  return (working.length > 0 ? working : pools).flat();
}

export function currencySymbol(currency?: string | null): string {
  if (!currency || currency === "USD") return "$";
  return currency === "CNY" ? "¥" : `${currency} `;
}

export function formatCountdown(isoTime: string | null, nowMs: number): string {
  if (!isoTime) return "No active timer";
  const target = Date.parse(isoTime);
  if (Number.isNaN(target)) return "Scheduled";
  const diffSec = Math.max(0, Math.floor((target - nowMs) / 1000));
  if (diffSec === 0) return "Refreshing soon";

  const days = Math.floor(diffSec / 86400);
  const hours = Math.floor((diffSec % 86400) / 3600);
  const mins = Math.floor((diffSec % 3600) / 60);
  const secs = diffSec % 60;

  if (days > 0) {
    return `${days}d ${hours}h ${mins}m`;
  }
  if (hours > 0) {
    return `${hours}h ${String(mins).padStart(2, "0")}m ${String(secs).padStart(2, "0")}s`;
  }
  return `${mins}m ${String(secs).padStart(2, "0")}s`;
}

export function formatCountdownCompact(isoTime: string | null, nowMs: number): string {
  if (!isoTime) return "—";
  const target = Date.parse(isoTime);
  if (Number.isNaN(target)) return "Scheduled";
  const diffSec = Math.max(0, Math.floor((target - nowMs) / 1000));
  if (diffSec === 0) return "now";

  const days = Math.floor(diffSec / 86400);
  const hours = Math.floor((diffSec % 86400) / 3600);
  const mins = Math.floor((diffSec % 3600) / 60);

  if (days > 0) {
    return hours > 0 ? `${days}d ${hours}h` : `${days}d`;
  }
  if (hours > 0) {
    return mins > 0 ? `${hours}h ${mins}m` : `${hours}h`;
  }
  return `${Math.max(1, mins)}m`;
}

let use24hClock: boolean | undefined;

/** Follows the desktop's clock setting; `undefined` keeps the language's default. */
export function setUse24hClock(value: boolean | null | undefined) {
  use24hClock = value ?? undefined;
}

export function formatDateTime(
  value: number | Date,
  options: Intl.DateTimeFormatOptions,
): string {
  return new Date(value).toLocaleString([], {
    ...options,
    ...(use24hClock === undefined
      ? {}
      : { hourCycle: use24hClock ? "h23" : "h12" }),
  });
}

export function formatLocalResetClock(isoTime: string | null): string | undefined {
  if (!isoTime) return undefined;
  const ts = Date.parse(isoTime);
  if (Number.isNaN(ts)) return undefined;
  const target = new Date(ts);
  const now = new Date();
  const sameDay =
    target.getFullYear() === now.getFullYear() &&
    target.getMonth() === now.getMonth() &&
    target.getDate() === now.getDate();

  const tomorrow = new Date(now);
  tomorrow.setDate(now.getDate() + 1);
  const isTomorrow =
    target.getFullYear() === tomorrow.getFullYear() &&
    target.getMonth() === tomorrow.getMonth() &&
    target.getDate() === tomorrow.getDate();

  const timeStr = formatDateTime(target, {
    hour: "2-digit",
    minute: "2-digit",
  });

  if (sameDay) return `Resets today at ${timeStr}`;
  if (isTomorrow) return `Resets tomorrow at ${timeStr}`;
  const dateStr = target.toLocaleDateString([], {
    weekday: "short",
    month: "short",
    day: "numeric",
  });
  return `Resets ${dateStr} at ${timeStr}`;
}

export function formatRelativeTime(isoTime: string | null, nowMs: number): string {
  if (!isoTime) return "Pending";
  const ts = Date.parse(isoTime);
  if (Number.isNaN(ts)) return "Unknown";
  const diffSec = Math.max(0, Math.floor((nowMs - ts) / 1000));
  if (diffSec < 8) return "Just now";
  if (diffSec < 60) return `${diffSec}s ago`;
  const mins = Math.floor(diffSec / 60);
  if (mins < 60) return `${mins}m ago`;
  const hrs = Math.floor(mins / 60);
  return `${hrs}h ago`;
}

export function formatHoursShort(hours: number): string {
  if (!Number.isFinite(hours) || hours <= 0) return "<1m";
  if (hours < 1) {
    return `${Math.max(1, Math.round(hours * 60))}m`;
  }
  if (hours < 48) {
    const h = Math.floor(hours);
    const m = Math.round((hours - h) * 60);
    return m > 0 ? `${h}h ${m}m` : `${h}h`;
  }
  const d = Math.floor(hours / 24);
  const h = Math.round(hours % 24);
  return h > 0 ? `${d}d ${h}h` : `${d}d`;
}

export function getHealthColor(
  remainingRatio: number,
  warnThresholdPct = 50,
  criticalThresholdPct = 20,
): string {
  const pct = remainingRatio * 100;
  const warn = Math.max(1, Math.min(95, warnThresholdPct));
  const crit = Math.max(1, Math.min(warn, criticalThresholdPct));
  if (pct > warn) return "var(--emerald)";
  if (pct > crit) return "var(--amber)";
  return "var(--red)";
}

/**
 * Returns raw hex health color for SVG/Canvas contexts that prefer concrete values
 * while still honoring theme-aware thresholds.
 */
export function getHealthColorHex(
  remainingRatio: number,
  warnThresholdPct = 50,
  criticalThresholdPct = 20,
): string {
  const pct = remainingRatio * 100;
  const warn = Math.max(1, Math.min(95, warnThresholdPct));
  const crit = Math.max(1, Math.min(warn, criticalThresholdPct));
  if (pct > warn) return "#10b981";
  if (pct > crit) return "#f59e0b";
  return "#ef4444";
}

export function computeSafePacePctPerHr(
  remainingFraction: number,
  hoursUntilReset: number | null,
): number | null {
  if (hoursUntilReset === null || !Number.isFinite(hoursUntilReset) || hoursUntilReset <= 0.05) {
    return null;
  }
  const remPct = Math.max(0, Math.min(100, remainingFraction * 100));
  return remPct / hoursUntilReset;
}

export function formatUnitValue(
  value: number,
  unit: ManualUnit,
  currency?: string | null,
): string {
  switch (unit) {
    case "percent":
      return `${Math.round(value)}%`;
    case "usd":
      return `${currencySymbol(currency)}${value.toFixed(value >= 100 ? 0 : 2)}`;
    case "credits":
      return `${Math.round(value).toLocaleString()} cr`;
    case "requests":
      return `${Math.round(value).toLocaleString()} req`;
    default:
      return `${Math.round(value)}`;
  }
}

export function formatUnitDelta(
  delta: number,
  unit: ManualUnit,
  currency?: string | null,
): string {
  const sign = delta > 0 ? "+" : delta < 0 ? "-" : "";
  const abs = Math.abs(delta);
  switch (unit) {
    case "percent":
      return `${sign}${Math.round(abs)}%`;
    case "usd":
      return `${sign}${currencySymbol(currency)}${abs.toFixed(abs >= 100 ? 0 : 2)}`;
    case "credits":
      return `${sign}${Math.round(abs).toLocaleString()}`;
    case "requests":
      return `${sign}${Math.round(abs).toLocaleString()}`;
    default:
      return `${sign}${Math.round(abs)}`;
  }
}

export function buildFleetStatusReport(
  providers: ProviderSnapshot[],
  manualServices: ManualService[],
  nowMs: number = Date.now(),
): string {
  const lines: string[] = ["AI Arsenal — Fleet Quota Snapshot"];
  for (const p of providers) {
    if (p.status !== "ok") {
      lines.push(`• ${p.name}: Offline`);
      continue;
    }
    const bucketBits: string[] = [];
    for (const g of p.groups) {
      for (const b of g.buckets) {
        if (!hasReading(b)) continue;
        const pct = Math.round(
          Math.max(0, Math.min(1, b.remainingFraction)) * 100,
        );
        const win = b.window === "weekly" ? "wk" : b.window;
        const reset = b.resetTime
          ? ` (${formatCountdownCompact(b.resetTime, nowMs)})`
          : "";
        bucketBits.push(`${win} ${pct}%${reset}`);
      }
    }
    if (bucketBits.length > 0) {
      lines.push(`• ${p.name}: ${bucketBits.join(" · ")}`);
    } else if (p.metrics.length > 0) {
      const m = p.metrics
        .slice(0, 2)
        .map((x) => `${x.label}: ${x.value}`)
        .join(" · ");
      lines.push(`• ${p.name}: ${m}`);
    } else {
      lines.push(`• ${p.name}: Online`);
    }
  }
  if (manualServices.length > 0) {
    const manualBits = manualServices.map((s) => {
      const val = formatUnitValue(s.currentValue, s.unit, s.currency);
      const max = s.unit === "percent" ? "" : `/${formatUnitValue(s.maxValue, s.unit, s.currency)}`;
      return `${s.name} ${val}${max}`;
    });
    lines.push(`• My Arsenal: ${manualBits.join(" · ")}`);
  }
  return lines.join("\n");
}

/** Horizontal position (0 to 1) of each chart point: by time when known, else evenly. */
export function sparklineOffsets(count: number, times?: number[]): number[] {
  const even = Array.from({ length: count }, (_, i) =>
    count > 1 ? i / (count - 1) : 0,
  );
  if (!times || times.length !== count || count < 2) return even;
  const start = times[0];
  const span = times[count - 1] - start;
  if (!(span > 0)) return even;
  return times.map((ts) => Math.max(0, Math.min(1, (ts - start) / span)));
}

/** Whether reminders are muted for this one reset (same half-hour tolerance as the backend). */
export function isCycleMuted(
  cycles: Record<string, number>,
  bucketId: string,
  resetIso?: string | null,
): boolean {
  const epoch = cycles[bucketId];
  if (epoch === undefined || !resetIso) return false;
  return Math.abs(Date.parse(resetIso) / 1000 - epoch) <= 1800;
}
