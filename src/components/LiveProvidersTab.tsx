import React, { useCallback, useEffect, useMemo, useState } from "react";
import {
  Activity,
  AlertTriangle,
  ArrowRight,
  BarChart3,
  Bell,
  BellOff,
  BellRing,
  ChevronDown,
  Clock,
  Coins,
  Copy,
  EyeOff,
  Flame,
  Gauge,
  Info,
  Link2,
  Plus,
  RefreshCw,
  Settings,
  ShieldCheck,
  Wallet,
  X,
} from "lucide-react";
import {
  ClaudeBrandIcon,
  DeepSeekBrandIcon,
  GeminiBrandIcon,
  OpenAIBrandIcon,
  OpenRouterBrandIcon,
} from "./BrandIcons";
import { getBucketHistory } from "../api";
import type {
  BurnRateStats,
  DailyActivityPoint,
  ExpiringQuotaInfo,
  HistoryPoint,
  ManualService,
  ProviderMeta,
  ProviderSnapshot,
  QuotaBucket,
  TokenTotals,
  TokenUsage,
} from "../types";
import {
  BURN_RATE_ACTIVE_THRESHOLD,
  computeDepletesBeforeReset,
  getProviderMeta,
  isLongResetWindow,
  usableReadings,
  formatDateTime,
  computeSafePacePctPerHr,
  formatCountdownCompact,
  formatHoursShort,
  formatLocalResetClock,
  getHealthColor,
  formatRelativeTime,
  getHealthColorHex,
  isCycleMuted,
} from "../utils/format";
import { CountdownText, useMinuteClockMs } from "./ClockText";
import { ResetHorizon } from "./ResetHorizon";
import { Sparkline } from "./Sparkline";
import { TacticalAdvisor } from "./TacticalAdvisor";

export type HudDensity = "bento" | "detailed";

interface LiveProvidersTabProps {
  providers: ProviderSnapshot[];
  providerCatalog?: ProviderMeta[];
  manualServices: ManualService[];
  burnRates: BurnRateStats[];
  expiringQuotas: ExpiringQuotaInfo[];
  warnThresholdPct: number;
  criticalThresholdPct: number;
  resetMinRemainingPct: number;
  resetWatchActive: boolean;
  claudeBridgeInstalled: boolean;
  refreshing: boolean;
  refreshingProviderId: string | null;
  density: HudDensity;
  miniMode?: boolean;
  filterId: string;
  onFilterChange: (id: string) => void;
  onRefreshProvider: (providerId: string) => void;
  onHideProvider: (providerId: string) => void;
  mutedProviders: string[];
  mutedResetCycles: Record<string, number>;
  onToggleMuteProvider: (id: string) => void;
  onToggleMuteCycle: (bucketId: string, resetIso: string) => void;
  onToggleClaudeBridge: (enabled: boolean) => Promise<boolean>;
  onJumpToManual: () => void;
  onJumpToCliSettings: () => void;
  onCopyText: (text: string, label: string) => void;
}

const SEGMENTS_DETAILED = 20;
const SEGMENTS_BENTO = 12;
const SEGMENT_INDICES_DETAILED = Array.from(
  { length: SEGMENTS_DETAILED },
  (_, i) => i,
);
const SEGMENT_INDICES_BENTO = Array.from(
  { length: SEGMENTS_BENTO },
  (_, i) => i,
);
const EMPTY_EXPIRING: ExpiringQuotaInfo[] = [];

function providerIcon(id: string) {
  switch (id) {
    case "antigravity":
      return <GeminiBrandIcon size={14} />;
    case "codex":
      return <OpenAIBrandIcon size={14} />;
    case "claude":
      return <ClaudeBrandIcon size={14} />;
    case "deepseek-api":
      return <DeepSeekBrandIcon size={14} />;
    case "openrouter-api":
      return <OpenRouterBrandIcon size={14} />;
    default:
      return <Activity size={14} />;
  }
}

function shortProviderLabel(
  catalog: ProviderMeta[] | undefined,
  p: ProviderSnapshot,
): string {
  const meta = getProviderMeta(catalog, p.id, p.name);
  return p.id === "antigravity" ? meta.name : meta.shortName;
}

const MiniRadialGauge: React.FC<{
  fraction: number | null;
  color: string;
  isError: boolean;
}> = React.memo(({ fraction, color, isError }) => {
  const r = 13;
  const c = 2 * Math.PI * r;
  const safe = fraction === null ? 0 : Math.max(0, Math.min(1, fraction));
  const offset = c * (1 - safe);
  const label = isError
    ? "!"
    : fraction === null
      ? "—"
      : `${Math.round(safe * 100)}`;

  return (
    <div className="pulse-ring-wrap">
      <svg width="34" height="34" viewBox="0 0 34 34" aria-hidden="true">
        <circle
          cx="17"
          cy="17"
          r={r}
          fill="none"
          stroke="var(--ring-track)"
          strokeWidth="3"
        />
        <circle
          cx="17"
          cy="17"
          r={r}
          fill="none"
          stroke={isError ? "var(--red)" : color}
          strokeWidth="3"
          strokeLinecap="round"
          strokeDasharray={c}
          strokeDashoffset={isError ? 0 : offset}
          transform="rotate(-90 17 17)"
        />
      </svg>
      <span
        className="pulse-ring-val"
        style={{ color: isError ? "var(--red)" : undefined }}
      >
        {label}
      </span>
    </div>
  );
});

function formatCompactTokens(n: number): string {
  if (n >= 1_000_000) return `${(n / 1_000_000).toFixed(1)}M`;
  if (n >= 1_000) return `${(n / 1_000).toFixed(1)}k`;
  return String(n);
}

const DailyActivityBars: React.FC<{
  points: DailyActivityPoint[];
  accentColor: string;
  compact?: boolean;
}> = React.memo(({ points, accentColor, compact = false }) => {
  const [hoveredIdx, setHoveredIdx] = useState<number | null>(null);
  const maxTokens = points.reduce((m, p) => Math.max(m, p.tokens), 0);
  const totalTurns = points.reduce((s, p) => s + p.turns, 0);
  const hovered = hoveredIdx !== null ? points[hoveredIdx] : null;

  return (
    <div
      className={`activity-bars-card ${compact ? "is-compact" : ""}`}
      style={{ "--bar-accent": accentColor } as React.CSSProperties}
    >
      <div className="activity-bars-head">
        <span className="activity-bars-title">
          <BarChart3 size={11} />
          <span>7-Day Activity</span>
        </span>
        <span
          className={`activity-bars-summary ${hovered ? "is-inspecting" : ""}`}
        >
          {hovered ? (
            <>
              <strong>
                {hovered.label === "Today" ? "Today" : hovered.date.slice(5)}
              </strong>
              {" · "}
              {formatCompactTokens(hovered.tokens)}
              {" · "}
              {hovered.turns}t
            </>
          ) : (
            <>
              {totalTurns} {totalTurns === 1 ? "turn" : "turns"}
              {maxTokens > 0 ? ` · peak ${formatCompactTokens(maxTokens)}` : ""}
            </>
          )}
        </span>
      </div>
      <div className="activity-bars-grid">
        {points.map((pt, idx) => {
          const pct =
            maxTokens > 0 && pt.tokens > 0
              ? Math.max(6, Math.round((pt.tokens / maxTokens) * 100))
              : 3;
          const isToday = pt.label === "Today";
          const isActive = hoveredIdx === idx;
          return (
            <div
              key={pt.date}
              className={`activity-bar-col ${isToday ? "is-today" : ""} ${isActive ? "is-hovered" : ""}`}
              tabIndex={0}
              onMouseEnter={() => setHoveredIdx(idx)}
              onMouseLeave={() => setHoveredIdx(null)}
              onFocus={() => setHoveredIdx(idx)}
              onBlur={() => setHoveredIdx(null)}
              aria-label={`${pt.date}: ${formatCompactTokens(pt.tokens)} tokens, ${pt.turns} turns`}
            >
              <div className="activity-bar-track">
                <div
                  className={`activity-bar-fill ${pt.tokens === 0 ? "is-empty" : ""}`}
                  style={{ height: `${pct}%` }}
                />
              </div>
              <span className="activity-bar-label">
                {isToday ? "Today" : pt.label.slice(0, 2)}
              </span>
            </div>
          );
        })}
      </div>
    </div>
  );
});

/** Providers that can send alerts; prepaid balances never do. */

const HISTORY_RANGES = [
  { hours: 24, label: "24h" },
  { hours: 72, label: "3d" },
  { hours: 168, label: "7d" },
];

const BucketHistory: React.FC<{
  bucketId: string;
  color: string;
  /** Reloads the chart when new samples arrive. */
  refreshKey: number;
}> = ({ bucketId, color, refreshKey }) => {
  const [hours, setHours] = useState(24);
  const [points, setPoints] = useState<HistoryPoint[] | null>(null);

  useEffect(() => {
    let cancelled = false;
    getBucketHistory(bucketId, hours)
      .then((next) => !cancelled && setPoints(next))
      .catch(() => !cancelled && setPoints([]));
    return () => {
      cancelled = true;
    };
  }, [bucketId, hours, refreshKey]);

  return (
    <div className="bucket-history">
      <div className="bucket-history-head">
        <span>
          {points && points.length >= 2
            ? `Since ${formatDateTime(points[0].ts, {
                weekday: "short",
                hour: "2-digit",
                minute: "2-digit",
              })}`
            : "History"}
        </span>
        <div role="group" aria-label="History period">
          {HISTORY_RANGES.map((range) => (
            <button
              key={range.hours}
              type="button"
              className={`history-chip ${hours === range.hours ? "is-active" : ""}`}
              aria-pressed={hours === range.hours}
              onClick={() => setHours(range.hours)}
            >
              {range.label}
            </button>
          ))}
        </div>
      </div>
      <div className="analytics-spark-large">
        {points && points.length < 2 ? (
          <span className="bucket-history-empty">
            Not enough readings in this period yet
          </span>
        ) : (
          <Sparkline
            points={points?.map((p) => p.remainingFraction) ?? []}
            times={points?.map((p) => p.ts)}
            color={color}
            width={360}
            height={56}
          />
        )}
      </div>
    </div>
  );
};

const TokenBreakdown: React.FC<{ usage: TokenUsage }> = ({ usage }) => {
  const rows: Array<[string, TokenTotals]> = [
    ["5h", usage.fiveHour],
    ["7d", usage.sevenDay],
  ];
  if (rows.every(([, t]) => t.input + t.output + t.cacheWrite + t.cacheRead === 0)) {
    return null;
  }
  return (
    <table className="token-breakdown">
      <thead>
        <tr>
          <th scope="col">Tokens</th>
          <th scope="col">Input</th>
          <th scope="col">Output</th>
          <th scope="col">Cache write</th>
          <th
            scope="col"
            title="Context re-read on every turn. Not included in the totals."
          >
            Cache read
          </th>
        </tr>
      </thead>
      <tbody>
        {rows.map(([label, t]) => (
          <tr key={label}>
            <th scope="row">{label}</th>
            <td>{formatCompactTokens(t.input)}</td>
            <td>{formatCompactTokens(t.output)}</td>
            <td>{formatCompactTokens(t.cacheWrite)}</td>
            <td className="is-muted">{formatCompactTokens(t.cacheRead)}</td>
          </tr>
        ))}
      </tbody>
    </table>
  );
};

const BucketCard: React.FC<{
  bucket: QuotaBucket;
  stats?: BurnRateStats;
  expiring?: ExpiringQuotaInfo;
  warnThresholdPct: number;
  criticalThresholdPct: number;
  bento?: boolean;
  fullWidthBento?: boolean;
  /** Reset reminders are off for this cycle. */
  cycleMuted: boolean;
  onToggleMuteCycle: (bucketId: string, resetIso: string) => void;
}> = React.memo(
  ({
    bucket,
    stats,
    expiring,
    warnThresholdPct,
    criticalThresholdPct,
    bento = false,
    fullWidthBento = false,
    cycleMuted,
    onToggleMuteCycle,
  }) => {
    const nowMs = useMinuteClockMs();
    const [expanded, setExpanded] = useState(false);

    const pct = Math.max(0, Math.min(100, bucket.remainingFraction * 100));
    const isUnknown = Boolean(bucket.unknown);
    const color = isUnknown
      ? "var(--text-muted)"
      : getHealthColor(
          bucket.remainingFraction,
          warnThresholdPct,
          criticalThresholdPct,
        );
    const sparkColor = isUnknown
      ? "#64748b"
      : getHealthColorHex(
          bucket.remainingFraction,
          warnThresholdPct,
          criticalThresholdPct,
        );
    const pctLabel = isUnknown ? (
      <span title="The provider did not report a number for this limit">—</span>
    ) : (
      <>
        {pct.toFixed(pct < 10 ? 1 : 0)}
        <span className="bucket-pct-sym">%</span>
      </>
    );
    // Keep segment aspect ratio uniform: 12 segments only in 2-col grid, 20 when full-width
    const useCompactSegs = bento && !fullWidthBento;
    const segCount = useCompactSegs ? SEGMENTS_BENTO : SEGMENTS_DETAILED;
    const segIndices = useCompactSegs
      ? SEGMENT_INDICES_BENTO
      : SEGMENT_INDICES_DETAILED;
    const litCount = Math.round(bucket.remainingFraction * segCount);

    const windowShort =
      bucket.window === "5h"
        ? "5H WINDOW"
        : bucket.window === "weekly"
          ? "WEEKLY CAP"
          : bucket.window.toUpperCase();

    const hoursUntilReset = useMemo(() => {
      if (!bucket.resetTime || bucket.expired) return null;
      const ts = Date.parse(bucket.resetTime);
      if (Number.isNaN(ts)) return null;
      const hrs = (ts - nowMs) / 3_600_000;
      return hrs > 0 ? hrs : null;
    }, [bucket.resetTime, bucket.expired, nowMs]);

    const burnRate = stats?.percentPerHour ?? 0;
    const safePace = computeSafePacePctPerHr(
      bucket.remainingFraction,
      hoursUntilReset,
    );
    const depletesBeforeReset = computeDepletesBeforeReset(
      bucket.remainingFraction,
      burnRate,
      hoursUntilReset,
      stats?.estimatedHoursLeft,
    );

    const sparkTimes = stats?.sparkline.length ? stats.sparklineTs : undefined;
    const sparkPoints = useMemo(
      () =>
        stats && stats.sparkline.length > 0
          ? stats.sparkline
          : [bucket.remainingFraction, bucket.remainingFraction],
      [stats, bucket.remainingFraction],
    );

    const min24h = Math.round(
      sparkPoints.reduce((m, v) => Math.min(m, v), 1) * 100,
    );
    const max24h = Math.round(
      sparkPoints.reduce((m, v) => Math.max(m, v), 0) * 100,
    );

    const analyticsDrawer = expanded && (
      <div
        className="bucket-analytics-drawer"
        onClick={(e) => e.stopPropagation()}
      >
        <div className="analytics-metrics-row">
          <div className="analytics-stat">
            <span>Safe Pace</span>
            <strong>
              {safePace !== null ? `${safePace.toFixed(1)}%/h` : "—"}
            </strong>
          </div>
          <div className="analytics-stat">
            <span>24h Range</span>
            <strong>
              {min24h}%–{max24h}%
            </strong>
          </div>
          <div className="analytics-stat">
            <span>Samples</span>
            <strong>{stats?.sampleCount ?? 1}</strong>
          </div>
        </div>
        <BucketHistory
          bucketId={bucket.id}
          color={sparkColor}
          refreshKey={stats?.sampleCount ?? 0}
        />
        <div className="analytics-reset-foot">
          <span>
            {bucket.resetTime
              ? formatLocalResetClock(bucket.resetTime) ?? "Scheduled reset"
              : "No active reset window"}
          </span>
          {stats?.estimatedHoursLeft !== null &&
            stats?.estimatedHoursLeft !== undefined && (
              <span className={depletesBeforeReset ? "is-danger" : ""}>
                Est. {formatHoursShort(stats.estimatedHoursLeft)} at current pace
              </span>
            )}
        </div>
        {bucket.resetTime && !bucket.expired && isLongResetWindow(bucket) && (
          <button
            type="button"
            className="mute-cycle-btn"
            aria-pressed={cycleMuted}
            onClick={() => onToggleMuteCycle(bucket.id, bucket.resetTime!)}
          >
            {cycleMuted ? <BellRing size={11} /> : <BellOff size={11} />}
            <span>
              {cycleMuted
                ? "Turn reset reminders back on"
                : "Mute reset reminders for this cycle"}
            </span>
          </button>
        )}
      </div>
    );

    if (bento) {
      return (
        <div
          className={`bucket-card is-bento ${bucket.expired ? "is-expired" : ""} ${expiring ? "is-expiring-soon" : ""} ${expanded ? "is-expanded" : ""}`}
          style={{ "--bucket-accent": color } as React.CSSProperties}
          role="button"
          tabIndex={0}
          aria-expanded={expanded}
          onClick={() => setExpanded((v) => !v)}
          onKeyDown={(e) => {
            if (e.key === "Enter" || e.key === " ") {
              e.preventDefault();
              setExpanded((v) => !v);
            }
          }}
        >
          <div className="bento-head">
            <div className="bucket-pill-row">
              <span className="bucket-window-pill">{windowShort}</span>
              {expiring && (
                <span
                  className={`bucket-reset-badge ${expiring.milestoneHour <= 12 ? "is-hourly" : ""}`}
                  title="Unused quota expiring soon — alerts active"
                >
                  <BellRing size={8} />
                </span>
              )}
              <ChevronDown
                size={10}
                className={`bucket-chevron ${expanded ? "is-open" : ""}`}
              />
            </div>
            <div className="bucket-pct is-bento" style={{ color }}>
              {pctLabel}
            </div>
          </div>

          <div
            className={`bucket-bar-track ${useCompactSegs ? "is-bento" : ""}`}
            aria-hidden="true"
          >
            {segIndices.map((idx) => {
              const lit = idx < litCount;
              return (
                <span
                  key={idx}
                  className={`bucket-seg ${lit ? "is-lit" : ""}`}
                  style={
                    lit
                      ? {
                          backgroundColor: color,
                          opacity: 0.45 + (0.55 * (idx + 1)) / segCount,
                        }
                      : undefined
                  }
                />
              );
            })}
          </div>

          <div className="bento-foot">
            <div className="bento-meta-col">
              <span className="bento-stat-line">
                <Clock size={9} />
                <CountdownText
                  isoTime={bucket.resetTime}
                  expired={bucket.expired}
                  compact
                  fallback="Idle"
                />
              </span>
              <span
                className={`bento-stat-line ${depletesBeforeReset ? "is-danger" : "is-muted"}`}
              >
                <Flame size={9} />
                {burnRate > BURN_RATE_ACTIVE_THRESHOLD ? (
                  <span>
                    -{burnRate.toFixed(1)}%/h
                    {depletesBeforeReset ? " !" : ""}
                  </span>
                ) : safePace !== null ? (
                  <span>
                    <Gauge size={8} style={{ verticalAlign: "-1px", marginRight: 2 }} />
                    {safePace.toFixed(0)}%/h ok
                  </span>
                ) : (
                  <span>Steady</span>
                )}
              </span>
            </div>
            <div
              className="bucket-spark-wrap is-bento"
              title={
                depletesBeforeReset
                  ? "Current burn rate projects depletion before reset"
                  : "Click card for burn-rate analytics"
              }
            >
              <Sparkline
                points={sparkPoints}
                times={sparkTimes}
                color={sparkColor}
                width={64}
                height={20}
                burnRatePctPerHr={burnRate}
                hoursUntilReset={hoursUntilReset}
              />
            </div>
          </div>

          {analyticsDrawer}
        </div>
      );
    }

    return (
      <div
        className={`bucket-card ${bucket.expired ? "is-expired" : ""} ${expiring ? "is-expiring-soon" : ""} ${expanded ? "is-expanded" : ""}`}
        style={{ "--bucket-accent": color } as React.CSSProperties}
        role="button"
        tabIndex={0}
        aria-expanded={expanded}
        onClick={() => setExpanded((v) => !v)}
        onKeyDown={(e) => {
          if (e.key === "Enter" || e.key === " ") {
            e.preventDefault();
            setExpanded((v) => !v);
          }
        }}
      >
        <div className="bucket-top">
          <div className="bucket-meta">
            <div className="bucket-pill-row">
              <span className="bucket-window-pill">{windowShort}</span>
              {expiring && (
                <span
                  className={`bucket-reset-badge ${expiring.milestoneHour <= 12 ? "is-hourly" : ""}`}
                  title="Unused quota expiring soon — tray reminders active"
                >
                  <BellRing size={9} />
                  <span>
                    {expiring.milestoneHour <= 12
                      ? "HOURLY ALERT"
                      : "USE BEFORE RESET"}
                  </span>
                </span>
              )}
              {depletesBeforeReset && (
                <span
                  className="bucket-deplete-badge"
                  title="At current pace, quota is projected to hit 0% before reset"
                >
                  DEPLETES EARLY
                </span>
              )}
              <ChevronDown
                size={11}
                className={`bucket-chevron ${expanded ? "is-open" : ""}`}
              />
            </div>
            <span className="bucket-name">{bucket.name}</span>
          </div>
          <div className="bucket-pct" style={{ color }}>
            {pctLabel}
          </div>
        </div>

        <div className="bucket-bar-track" aria-hidden="true">
          {segIndices.map((idx) => {
            const lit = idx < litCount;
            return (
              <span
                key={idx}
                className={`bucket-seg ${lit ? "is-lit" : ""}`}
                style={
                  lit
                    ? {
                        backgroundColor: color,
                        opacity: 0.45 + (0.55 * (idx + 1)) / segCount,
                      }
                    : undefined
                }
              />
            );
          })}
        </div>

        <div className="bucket-bottom">
          <div className="bucket-info-col">
            <div className="bucket-stat-line">
              <Clock size={11} />
              <CountdownText
                isoTime={bucket.resetTime}
                expired={bucket.expired}
              />
            </div>
            <div className="bucket-stat-line is-muted">
              <Flame size={11} />
              {stats && burnRate > BURN_RATE_ACTIVE_THRESHOLD ? (
                <span>
                  -{burnRate.toFixed(1)}%/hr
                  {stats.estimatedHoursLeft !== null
                    ? ` · ~${formatHoursShort(stats.estimatedHoursLeft)} left`
                    : ""}
                </span>
              ) : (
                <span>
                  {stats && stats.sampleCount > 1
                    ? `Steady (${stats.sampleCount} samples)`
                    : "Collecting burn rate..."}
                </span>
              )}
            </div>
          </div>

          <div
            className="bucket-spark-wrap"
            title={
              depletesBeforeReset
                ? "Dashed red line indicates projected depletion before reset"
                : "Click card for burn-rate analytics"
            }
          >
            <Sparkline
              points={sparkPoints}
              times={sparkTimes}
              color={sparkColor}
              burnRatePctPerHr={burnRate}
              hoursUntilReset={hoursUntilReset}
            />
          </div>
        </div>

        {analyticsDrawer}
      </div>
    );
  },
);

const ExpiringResetBanner: React.FC<{
  items: ExpiringQuotaInfo[];
  providerCatalog?: ProviderMeta[];
  filterId: string;
  onToggleFilter: (providerId: string) => void;
  onJumpToManual: () => void;
}> = React.memo(({ items, providerCatalog, filterId, onToggleFilter, onJumpToManual }) => {
  const nowMs = useMinuteClockMs();
  const liveItems = items.filter((item) => {
    const ts = Date.parse(item.resetTime);
    return Number.isNaN(ts) || ts > nowMs;
  });
  if (liveItems.length === 0) return null;

  const hasHourlyUrgency = liveItems.some((e) => e.milestoneHour <= 12);
  const maxMilestone = liveItems.reduce(
    (m, e) => Math.max(m, e.milestoneHour),
    0,
  );
  const bannerTitle = hasHourlyUrgency
    ? "Use Before Reset · Hourly Reminders Active"
    : maxMilestone >= 72
      ? "Unused Credits · Reset Within 3 Days"
      : maxMilestone >= 48
        ? "Unused Credits · Reset Within 2 Days"
        : "Unused Quota · Reset Within 24h";

  return (
    <div
      className={`expiring-banner ${hasHourlyUrgency ? "is-hourly" : ""}`}
      role="status"
    >
      <div className="expiring-banner-head">
        <BellRing size={12} />
        <strong>{bannerTitle}</strong>
      </div>
      <div className="expiring-chip-list">
        {liveItems.map((item) => {
          const isManual = item.providerId.startsWith("manual:");
          const shortName = isManual
            ? item.providerName
            : getProviderMeta(providerCatalog, item.providerId, item.providerName)
                .shortName;
          return (
            <button
              key={item.bucketId}
              type="button"
              className={`expiring-chip ${filterId === item.providerId ? "is-selected" : ""}`}
              onClick={() =>
                isManual ? onJumpToManual() : onToggleFilter(item.providerId)
              }
              title={`Focus ${item.providerName} — ${item.groupName}`}
            >
              <span className="expiring-chip-name">{shortName}</span>
              <span className="expiring-chip-pct">{item.remainingPct}%</span>
              <span className="expiring-chip-time">
                <CountdownText isoTime={item.resetTime} expired={false} compact />
              </span>
            </button>
          );
        })}
      </div>
    </div>
  );
});

export const LiveProvidersTab: React.FC<LiveProvidersTabProps> = ({
  providers,
  providerCatalog,
  manualServices,
  burnRates,
  expiringQuotas,
  warnThresholdPct,
  criticalThresholdPct,
  resetMinRemainingPct,
  resetWatchActive,
  claudeBridgeInstalled,
  refreshing,
  refreshingProviderId,
  density,
  miniMode = false,
  filterId,
  onFilterChange,
  onRefreshProvider,
  onHideProvider,
  mutedProviders,
  mutedResetCycles,
  onToggleMuteProvider,
  onToggleMuteCycle,
  onToggleClaudeBridge,
  onJumpToManual,
  onJumpToCliSettings,
  onCopyText,
}) => {
  const nowMs = useMinuteClockMs();

  // Auto-reset orphaned filter if a provider was hidden in Settings
  useEffect(() => {
    if (filterId !== "all" && providers.length > 0 && !providers.some((p) => p.id === filterId)) {
      onFilterChange("all");
    }
  }, [filterId, providers, onFilterChange]);

  const burnMap = useMemo(
    () => new Map(burnRates.map((b) => [b.bucketId, b])),
    [burnRates],
  );

  const expiringMap = useMemo(
    () =>
      new Map(
        (resetWatchActive ? expiringQuotas : [])
          .filter((e) => !e.muted)
          .map((e) => [e.bucketId, e]),
      ),
    [expiringQuotas, resetWatchActive],
  );

  const vaultGlance = useMemo(() => {
    if (manualServices.length === 0) return null;
    let usdLeft = 0;
    let usdCount = 0;
    let creditsLeft = 0;
    let creditsCount = 0;
    for (const s of manualServices) {
      const rem =
        s.displayMode === "remaining"
          ? s.currentValue
          : Math.max(0, s.maxValue - s.currentValue);
      if (s.unit === "usd" && !s.currency) {
        usdCount += 1;
        usdLeft += rem;
      } else if (s.unit === "credits") {
        creditsCount += 1;
        creditsLeft += rem;
      }
    }
    return {
      count: manualServices.length,
      usdLeft,
      usdCount,
      creditsLeft,
      creditsCount,
    };
  }, [manualServices]);

  const activeExpiring = useMemo(
    () =>
      resetWatchActive ? expiringQuotas.filter((e) => !e.muted) : EMPTY_EXPIRING,
    [expiringQuotas, resetWatchActive],
  );
  const isBento = density === "bento";

  const toggleFocus = useCallback(
    (pid: string) => {
      onFilterChange(filterId === pid ? "all" : pid);
    },
    [filterId, onFilterChange],
  );
  const handleCopySummary = useCallback(
    (summary: string) => onCopyText(summary, "Copied live quota summary"),
    [onCopyText],
  );

  if (providers.length === 0) {
    return (
      <div className="empty-card">
        <RefreshCw size={22} className="spin" />
        <p className="empty-title">Connecting to AI providers...</p>
        <p className="empty-sub">
          Reading Antigravity, OpenAI Codex, and Claude Code telemetry.
        </p>
      </div>
    );
  }

  const visibleProviders =
    filterId === "all"
      ? providers
      : providers.filter((p) => p.id === filterId);
  const renderedProviders =
    visibleProviders.length > 0 ? visibleProviders : providers;

  return (
    <div className="tab-stack">
      {/* Arsenal Pulse — 0.5-second glance strip across all live providers */}
      <div
        className="pulse-strip"
        style={{
          gridTemplateColumns: `repeat(${Math.min(3, providers.length)}, 1fr)`,
        }}
        role="tablist"
        aria-label="Provider quick filter"
      >
        {providers.map((p, idx) => {
          const activeBuckets = usableReadings(p);
          const minFrac =
            activeBuckets.length > 0
              ? activeBuckets.reduce(
                  (acc, b) => Math.min(acc, b.remainingFraction),
                  1,
                )
              : null;
          const isError = p.status !== "ok";
          const ringColor =
            minFrac !== null
              ? getHealthColor(minFrac, warnThresholdPct, criticalThresholdPct)
              : p.accentColor;
          const isSelected = filterId === p.id;
          const isDimmed = filterId !== "all" && !isSelected;

          // Non-redundant subtitle: nearest reset countdown or active burn rate
          const nearestReset = activeBuckets
            .map((b) => b.resetTime)
            .filter((t): t is string => Boolean(t))
            .map((t) => ({ iso: t, ts: Date.parse(t) }))
            .filter((x) => !Number.isNaN(x.ts) && x.ts > nowMs)
            .sort((a, b) => a.ts - b.ts)[0];
          const maxBurn = activeBuckets.reduce(
            (m, b) => Math.max(m, burnMap.get(b.id)?.percentPerHour ?? 0),
            0,
          );

          const subText = isError
            ? p.lastOkAt
              ? formatRelativeTime(p.lastOkAt, nowMs)
              : "Offline"
            : maxBurn >= 3.0
              ? `-${maxBurn.toFixed(1)}%/h`
              : nearestReset
                ? `↺ ${formatCountdownCompact(nearestReset.iso, nowMs)}`
                : p.metrics.find((m) => m.label.includes("5h"))?.value ??
                  p.badge ??
                  "Ready";

          return (
            <button
              key={p.id}
              type="button"
              role="tab"
              aria-selected={isSelected}
              className={`pulse-card ${isSelected ? "is-selected" : ""} ${isDimmed ? "is-dimmed" : ""}`}
              style={{ "--pulse-accent": p.accentColor } as React.CSSProperties}
              onClick={() => toggleFocus(p.id)}
              onKeyDown={(e) => {
                if (e.key === "ArrowRight") {
                  e.preventDefault();
                  const next = providers[(idx + 1) % providers.length];
                  if (next) onFilterChange(next.id);
                } else if (e.key === "ArrowLeft") {
                  e.preventDefault();
                  const prev =
                    providers[(idx - 1 + providers.length) % providers.length];
                  if (prev) onFilterChange(prev.id);
                }
              }}
              title={
                isSelected
                  ? `Showing ${shortProviderLabel(providerCatalog, p)} only — click or press 0 to show all`
                  : `Focus ${shortProviderLabel(providerCatalog, p)} (shortcut: ${idx + 1})`
              }
            >
              <MiniRadialGauge
                fraction={minFrac}
                color={ringColor}
                isError={isError}
              />
              <div className="pulse-meta">
                <span className="pulse-name">{shortProviderLabel(providerCatalog, p)}</span>
                <span className="pulse-sub">{subText}</span>
              </div>
              {isSelected && (
                <span className="pulse-clear-chip" aria-hidden="true">
                  <X size={9} />
                </span>
              )}
            </button>
          );
        })}
      </div>

      {/* Tactical Agent Advisor — context-aware routing & safe-pace recommendation */}
      <TacticalAdvisor
        providers={providers}
        providerCatalog={providerCatalog}
        burnRates={burnRates}
        expiringQuotas={activeExpiring}
        warnThresholdPct={warnThresholdPct}
        resetMinRemainingPct={resetMinRemainingPct}
        activeFilterId={filterId}
        onFocusProvider={toggleFocus}
        onJumpToManual={onJumpToManual}
        onCopyStatus={handleCopySummary}
      />

      {!miniMode && (
        <>
          {/* Reset Horizon — collapsible logarithmic visual timeline of all active reset windows */}
          {filterId === "all" && (
            <ResetHorizon
              providers={providers}
              providerCatalog={providerCatalog}
              manualServices={manualServices}
              resetMinRemainingPct={resetMinRemainingPct}
              onFocusProvider={toggleFocus}
              onJumpToManual={onJumpToManual}
            />
          )}

          {/* Compact AI Credit Vault Glance Pill */}
          {filterId === "all" && vaultGlance && (
            <button
              type="button"
              className="vault-glance-bar"
              onClick={onJumpToManual}
              title="Open AI Credit Vault (Google Flow, Higgsfield, API balances)"
            >
              <span className="vault-glance-tag">
                <Wallet size={11} />
                <span>VAULT</span>
              </span>
              <span className="vault-glance-metrics">
                {vaultGlance.usdCount > 0 && (
                  <span>
                    <strong>${vaultGlance.usdLeft.toFixed(2)}</strong> API
                  </span>
                )}
                {vaultGlance.creditsCount > 0 && (
                  <span>
                    <Coins size={10} style={{ verticalAlign: "-1px" }} />{" "}
                    <strong>
                      {Math.round(vaultGlance.creditsLeft).toLocaleString()}
                    </strong>{" "}
                    cr
                  </span>
                )}
                <span className="vault-glance-count">
                  {vaultGlance.count} tools
                </span>
              </span>
              <ArrowRight size={11} className="advisor-arrow" />
            </button>
          )}

          {/* Multi-chip expiring banner only when 2+ expiring buckets need individual chips;
              single expiring quotas are surfaced directly in TacticalAdvisor above */}
          {activeExpiring.length >= 2 && (
            <ExpiringResetBanner
              items={activeExpiring}
              providerCatalog={providerCatalog}
              filterId={filterId}
              onToggleFilter={toggleFocus}
              onJumpToManual={onJumpToManual}
            />
          )}

      {renderedProviders.map((provider) => {
        const meta = getProviderMeta(providerCatalog, provider.id, provider.name);
        const isOk = provider.status === "ok";
        // A failing provider keeps showing its last good reading, clearly marked as old
        const isStale = !isOk && Boolean(provider.lastOkAt);
        const hasData = isOk || isStale;
        const isMuted = mutedProviders.includes(provider.id);
        const isCardRefreshing =
          refreshing || refreshingProviderId === provider.id;
        return (
          <section
            key={provider.id}
            className={`provider-panel ${isBento ? "is-bento" : ""} ${isStale ? "is-stale" : ""}`}
            style={
              { "--prov-accent": provider.accentColor } as React.CSSProperties
            }
          >
            <div className="provider-header">
              <div className="provider-title-group">
                <div className="provider-badge-icon">
                  {providerIcon(provider.id)}
                </div>
                <div>
                  <div className="provider-name-row">
                    <h2>{provider.name}</h2>
                    <span
                      className={`status-pill ${isOk ? "is-ok" : "is-err"}`}
                    >
                      <span className="status-dot" />
                      {provider.badge ?? (isOk ? "LIVE" : "OFFLINE")}
                    </span>
                  </div>
                  {!isBento && (
                    <p className="provider-sub">
                      {provider.sourceLabel ?? "Live local telemetry"}
                    </p>
                  )}
                </div>
              </div>
              {meta.supportsMute && (
                <button
                  type="button"
                  className={`mini-action-btn is-mute ${isMuted ? "is-muted" : ""}`}
                  aria-pressed={isMuted}
                  onClick={() => onToggleMuteProvider(provider.id)}
                  title={
                    isMuted
                      ? `Turn ${provider.name} alerts back on`
                      : `Mute all ${provider.name} alerts`
                  }
                >
                  {isMuted ? <BellOff size={12} /> : <Bell size={12} />}
                </button>
              )}
              {meta.supportsRefresh && (
                <button
                  type="button"
                  className="mini-action-btn"
                  onClick={() => onRefreshProvider(provider.id)}
                  disabled={isCardRefreshing}
                  title={`Refresh ${provider.name} only`}
                >
                  <RefreshCw
                    size={12}
                    className={isCardRefreshing ? "spin" : ""}
                  />
                </button>
              )}
            </div>

            {!isOk && (
              <div className={`error-banner ${isStale ? "is-slim" : ""}`}>
                <AlertTriangle size={15} />
                <div className="error-text">
                  <strong>
                    {provider.lastOkAt
                      ? `Can't refresh · showing data from ${formatRelativeTime(provider.lastOkAt, nowMs)}`
                      : `Unable to fetch ${provider.name} usage`}
                  </strong>
                  <span>{provider.error ?? "Unknown error"}</span>
                  <div className="error-quick-actions">
                    {meta.cliInstallHint && (
                      <button
                        type="button"
                        className="error-chip-btn"
                        onClick={() =>
                          onCopyText(
                            meta.cliInstallHint!,
                            `Copied ${provider.name} command`,
                          )
                        }
                      >
                        <Copy size={10} />
                        <span>Copy CLI cmd</span>
                      </button>
                    )}
                    <button
                      type="button"
                      className="error-chip-btn"
                      onClick={onJumpToCliSettings}
                    >
                      <Settings size={10} />
                      <span>
                        {meta.supportsCliSettings
                          ? "CLI Settings"
                          : "API Key Settings"}
                      </span>
                    </button>
                    {meta.supportsHide && (
                      <button
                        type="button"
                        className="error-chip-btn"
                        onClick={() => onHideProvider(provider.id)}
                        title={`Hide ${provider.name} from Live Quota (re-enable anytime in Settings)`}
                      >
                        <EyeOff size={10} />
                        <span>Hide</span>
                      </button>
                    )}
                  </div>
                </div>
                {meta.supportsRefresh && (
                  <button
                    type="button"
                    className="retry-btn"
                    onClick={() => onRefreshProvider(provider.id)}
                    disabled={isCardRefreshing}
                  >
                    Retry
                  </button>
                )}
              </div>
            )}

            {hasData && provider.metrics.length > 0 && (
              <div
                className={`metric-chip-grid ${isBento ? "is-bento" : ""}`}
              >
                {provider.metrics.map((m) => (
                  <div key={m.label} className="metric-chip">
                    <span className="metric-chip-label">{m.label}</span>
                    <span className="metric-chip-value" title={m.value}>
                      {m.value}
                    </span>
                  </div>
                ))}
              </div>
            )}

            {hasData && provider.tokenUsage && !isBento && (
              <TokenBreakdown usage={provider.tokenUsage} />
            )}

            {hasData && provider.dailyActivity.length > 0 && (
              <DailyActivityBars
                points={provider.dailyActivity}
                accentColor={provider.accentColor}
                compact={isBento}
              />
            )}

            {hasData &&
              provider.groups.map((group) => {
                const useTwoCol = isBento && group.buckets.length >= 2;
                return (
                  <div key={group.id} className="quota-group">
                    <div className="quota-group-head">
                      <span className="quota-group-name">{group.name}</span>
                      {group.description && (
                        <span
                          className="quota-group-hint"
                          title={group.description}
                        >
                          {group.description.replace(
                            /^Models within this group:\s*/i,
                            "",
                          )}
                        </span>
                      )}
                    </div>
                    <div
                      className={`bucket-list ${useTwoCol ? "is-bento-grid" : ""}`}
                    >
                      {group.buckets.map((bucket) => (
                        <BucketCard
                          key={bucket.id}
                          bucket={bucket}
                          stats={burnMap.get(bucket.id)}
                          expiring={expiringMap.get(bucket.id)}
                          warnThresholdPct={warnThresholdPct}
                          criticalThresholdPct={criticalThresholdPct}
                          bento={isBento}
                          fullWidthBento={isBento && !useTwoCol}
                          cycleMuted={isCycleMuted(
                            mutedResetCycles,
                            bucket.id,
                            bucket.resetTime,
                          )}
                          onToggleMuteCycle={onToggleMuteCycle}
                        />
                      ))}
                    </div>
                  </div>
                );
              })}

            {isOk &&
              provider.id === "claude" &&
              provider.groups.length === 0 && (
                <div className="bridge-hint-box">
                  <Info size={14} className="bridge-hint-icon" />
                  <div className="bridge-hint-text">
                    <span>
                      {provider.description ??
                        "Run one prompt in Claude Code to populate live 5h & 7d quota bars."}
                    </span>
                  </div>
                  {!claudeBridgeInstalled && (
                    <button
                      type="button"
                      className="primary-pill-btn"
                      onClick={() => onToggleClaudeBridge(true)}
                    >
                      <Link2 size={12} />
                      <span>Link</span>
                    </button>
                  )}
                </div>
              )}
          </section>
        );
      })}

      <div className="extensible-card">
        <div className="extensible-left">
          <div className="extensible-icon">
            <Activity size={14} />
          </div>
          <div>
            <div className="extensible-title">
              <ShieldCheck size={12} />
              <span>Track More AI Tools</span>
            </div>
            <p className="extensible-sub">
              Add Cursor, OpenRouter, Midjourney, DeepSeek or custom credit
              pools with the interactive slidebar.
            </p>
          </div>
        </div>
        <button
          type="button"
          className="primary-pill-btn"
          onClick={onJumpToManual}
        >
          <Plus size={13} />
          <span>Track AI</span>
        </button>
      </div>
        </>
      )}
    </div>
  );
};
