import React, { useCallback, useMemo, useState } from "react";
import {
  Activity,
  AlertTriangle,
  ArrowRight,
  BarChart3,
  BellRing,
  Clock,
  Coins,
  Flame,
  Info,
  Link2,
  Plus,
  RefreshCw,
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
import type {
  BurnRateStats,
  DailyActivityPoint,
  ExpiringQuotaInfo,
  ManualService,
  ProviderSnapshot,
  QuotaBucket,
} from "../types";
import { formatHoursShort, getHealthColor } from "../utils/format";
import { CountdownText, useMinuteClockMs } from "./ClockText";
import { ResetHorizon } from "./ResetHorizon";
import { Sparkline } from "./Sparkline";
import { TacticalAdvisor } from "./TacticalAdvisor";

export type HudDensity = "bento" | "detailed";

interface LiveProvidersTabProps {
  providers: ProviderSnapshot[];
  manualServices: ManualService[];
  burnRates: BurnRateStats[];
  expiringQuotas: ExpiringQuotaInfo[];
  resetWatchActive: boolean;
  claudeBridgeInstalled: boolean;
  refreshing: boolean;
  density: HudDensity;
  miniMode?: boolean;
  filterId: string;
  onFilterChange: (id: string) => void;
  onRefresh: () => void;
  onToggleClaudeBridge: (enabled: boolean) => Promise<void>;
  onJumpToManual: () => void;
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
    case "codex":
      return <OpenAIBrandIcon size={14} />;
    case "claude":
      return <ClaudeBrandIcon size={14} />;
    case "deepseek-api":
      return <DeepSeekBrandIcon size={14} />;
    case "openrouter-api":
      return <OpenRouterBrandIcon size={14} />;
    default:
      return <GeminiBrandIcon size={14} />;
  }
}

function shortProviderLabel(p: ProviderSnapshot): string {
  if (p.id === "antigravity") return "Antigravity";
  if (p.id === "codex") return "Codex";
  if (p.id === "claude") return "Claude";
  if (p.id === "deepseek-api") return "DeepSeek";
  if (p.id === "openrouter-api") return "OpenRouter";
  return p.name;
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
          stroke={isError ? "#ef4444" : color}
          strokeWidth="3"
          strokeLinecap="round"
          strokeDasharray={c}
          strokeDashoffset={isError ? 0 : offset}
          transform="rotate(-90 17 17)"
        />
      </svg>
      <span
        className="pulse-ring-val"
        style={{ color: isError ? "#ef4444" : undefined }}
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
              <strong>{hovered.label === "Today" ? "Today" : hovered.date.slice(5)}</strong>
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
              ? Math.max(10, Math.round((pt.tokens / maxTokens) * 100))
              : 4;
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
                {isToday ? "Now" : pt.label.slice(0, 2)}
              </span>
            </div>
          );
        })}
      </div>
    </div>
  );
});

const BucketCard: React.FC<{
  bucket: QuotaBucket;
  stats?: BurnRateStats;
  expiring?: ExpiringQuotaInfo;
  bento?: boolean;
}> = React.memo(({ bucket, stats, expiring, bento = false }) => {
  const nowMs = useMinuteClockMs();
  const pct = Math.max(0, Math.min(100, bucket.remainingFraction * 100));
  const color = getHealthColor(bucket.remainingFraction);
  const segCount = bento ? SEGMENTS_BENTO : SEGMENTS_DETAILED;
  const segIndices = bento ? SEGMENT_INDICES_BENTO : SEGMENT_INDICES_DETAILED;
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
  const depletesBeforeReset =
    burnRate > 0.15 &&
    stats?.estimatedHoursLeft !== null &&
    stats?.estimatedHoursLeft !== undefined &&
    hoursUntilReset !== null &&
    stats.estimatedHoursLeft < hoursUntilReset;

  const sparkPoints = useMemo(
    () =>
      stats && stats.sparkline.length > 0
        ? stats.sparkline
        : [bucket.remainingFraction, bucket.remainingFraction],
    [stats, bucket.remainingFraction],
  );

  if (bento) {
    return (
      <div
        className={`bucket-card is-bento ${bucket.expired ? "is-expired" : ""} ${expiring ? "is-expiring-soon" : ""}`}
        style={{ "--bucket-accent": color } as React.CSSProperties}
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
          </div>
          <div className="bucket-pct is-bento" style={{ color }}>
            {pct.toFixed(pct < 10 ? 1 : 0)}
            <span className="bucket-pct-sym">%</span>
          </div>
        </div>

        <div className="bucket-bar-track is-bento" aria-hidden="true">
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
              {burnRate > 0.15 ? (
                <span>
                  -{burnRate.toFixed(1)}%/h
                  {depletesBeforeReset ? " !" : ""}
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
                : "Recent trend & projected trajectory"
            }
          >
            <Sparkline
              points={sparkPoints}
              color={color}
              width={64}
              height={20}
              burnRatePctPerHr={burnRate}
              hoursUntilReset={hoursUntilReset}
            />
          </div>
        </div>
      </div>
    );
  }

  return (
    <div
      className={`bucket-card ${bucket.expired ? "is-expired" : ""} ${expiring ? "is-expiring-soon" : ""}`}
      style={{ "--bucket-accent": color } as React.CSSProperties}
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
          </div>
          <span className="bucket-name">{bucket.name}</span>
        </div>
        <div className="bucket-pct" style={{ color }}>
          {pct.toFixed(pct < 10 ? 1 : 0)}
          <span className="bucket-pct-sym">%</span>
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
            {stats && burnRate > 0.15 ? (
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
              : "Recent remaining quota trend & forecast"
          }
        >
          <Sparkline
            points={sparkPoints}
            color={color}
            burnRatePctPerHr={burnRate}
            hoursUntilReset={hoursUntilReset}
          />
        </div>
      </div>
    </div>
  );
});

const ExpiringResetBanner: React.FC<{
  items: ExpiringQuotaInfo[];
  filterId: string;
  onToggleFilter: (providerId: string) => void;
  onJumpToManual: () => void;
}> = React.memo(({ items, filterId, onToggleFilter, onJumpToManual }) => {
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
          const shortName =
            item.providerId === "antigravity"
              ? "AGY"
              : item.providerId === "codex"
                ? "Codex"
                : item.providerId === "claude"
                  ? "Claude"
                  : item.providerName;
          return (
            <button
              key={item.bucketId}
              type="button"
              className={`expiring-chip ${filterId === item.providerId ? "is-selected" : ""}`}
              onClick={() => {
                if (item.providerId.startsWith("manual:")) {
                  onJumpToManual();
                } else {
                  onToggleFilter(item.providerId);
                }
              }}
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
  manualServices,
  burnRates,
  expiringQuotas,
  resetWatchActive,
  claudeBridgeInstalled,
  refreshing,
  density,
  miniMode = false,
  filterId,
  onFilterChange,
  onRefresh,
  onToggleClaudeBridge,
  onJumpToManual,
}) => {
  const burnMap = useMemo(
    () => new Map(burnRates.map((b) => [b.bucketId, b])),
    [burnRates],
  );

  const expiringMap = useMemo(
    () =>
      new Map(
        (resetWatchActive ? expiringQuotas : []).map((e) => [e.bucketId, e]),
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
      if (s.unit === "usd") {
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

  const activeExpiring = resetWatchActive ? expiringQuotas : EMPTY_EXPIRING;
  const isBento = density === "bento";

  const toggleFocus = useCallback(
    (pid: string) => {
      onFilterChange(filterId === pid ? "all" : pid);
    },
    [filterId, onFilterChange],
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

  return (
    <div className="tab-stack">
      {/* Arsenal Pulse — 0.5-second glance strip across all live providers */}
      <div
        className="pulse-strip"
        role="tablist"
        aria-label="Provider quick filter"
      >
        {providers.map((p, idx) => {
          const activeBuckets = p.groups
            .flatMap((g) => g.buckets)
            .filter((b) => !b.expired);
          const minFrac =
            activeBuckets.length > 0
              ? activeBuckets.reduce(
                  (acc, b) => Math.min(acc, b.remainingFraction),
                  1,
                )
              : null;
          const isError = p.status !== "ok";
          const ringColor =
            minFrac !== null ? getHealthColor(minFrac) : p.accentColor;
          const isSelected = filterId === p.id;
          const isDimmed = filterId !== "all" && !isSelected;
          const subText = isError
            ? "Offline"
            : minFrac !== null
              ? `${Math.round(minFrac * 100)}% min`
              : p.metrics.find((m) => m.label.includes("5h"))?.value ??
                p.badge ??
                "Ready";

          return (
            <button
              key={p.id}
              type="button"
              className={`pulse-card ${isSelected ? "is-selected" : ""} ${isDimmed ? "is-dimmed" : ""}`}
              style={{ "--pulse-accent": p.accentColor } as React.CSSProperties}
              onClick={() => toggleFocus(p.id)}
              title={
                isSelected
                  ? `Showing ${shortProviderLabel(p)} only — click or press 0 to show all`
                  : `Focus ${shortProviderLabel(p)} (shortcut: ${idx + 1})`
              }
            >
              <MiniRadialGauge
                fraction={minFrac}
                color={ringColor}
                isError={isError}
              />
              <div className="pulse-meta">
                <span className="pulse-name">{shortProviderLabel(p)}</span>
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

      {/* Tactical Agent Advisor — live optimal routing recommendation */}
      <TacticalAdvisor
        providers={providers}
        burnRates={burnRates}
        expiringQuotas={activeExpiring}
        activeFilterId={filterId}
        onFocusProvider={toggleFocus}
        onJumpToManual={onJumpToManual}
      />

      {!miniMode && (
        <>
          {/* Reset Horizon — logarithmic visual timeline of all active reset windows */}
          {filterId === "all" && (
            <ResetHorizon
              providers={providers}
              manualServices={manualServices}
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
              filterId={filterId}
              onToggleFilter={toggleFocus}
              onJumpToManual={onJumpToManual}
            />
          )}

      {visibleProviders.map((provider) => {
        const isOk = provider.status === "ok";
        return (
          <section
            key={provider.id}
            className={`provider-panel ${isBento ? "is-bento" : ""}`}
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
              <button
                type="button"
                className="mini-action-btn"
                onClick={onRefresh}
                disabled={refreshing}
                title={`Refresh ${provider.name} now`}
              >
                <RefreshCw size={12} className={refreshing ? "spin" : ""} />
              </button>
            </div>

            {!isOk && (
              <div className="error-banner">
                <AlertTriangle size={15} />
                <div className="error-text">
                  <strong>Unable to fetch {provider.name} usage</strong>
                  <span>{provider.error ?? "Unknown error"}</span>
                </div>
                <button
                  type="button"
                  className="retry-btn"
                  onClick={onRefresh}
                  disabled={refreshing}
                >
                  Retry
                </button>
              </div>
            )}

            {isOk && provider.metrics.length > 0 && (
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

            {isOk && provider.dailyActivity.length > 0 && (
              <DailyActivityBars
                points={provider.dailyActivity}
                accentColor={provider.accentColor}
                compact={isBento}
              />
            )}

            {isOk &&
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
                          bento={isBento}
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
