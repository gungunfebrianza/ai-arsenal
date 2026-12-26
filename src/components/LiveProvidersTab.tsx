import React, { useMemo, useState } from "react";
import {
  Activity,
  AlertTriangle,
  BarChart3,
  BellRing,
  Bot,
  Clock,
  Flame,
  Info,
  Link2,
  Plus,
  RefreshCw,
  ShieldCheck,
  Sparkles,
  Terminal,
} from "lucide-react";
import type {
  BurnRateStats,
  DailyActivityPoint,
  ExpiringQuotaInfo,
  ProviderSnapshot,
  QuotaBucket,
} from "../types";
import { formatHoursShort, getHealthColor } from "../utils/format";
import { CountdownText, useWallClockMs } from "./ClockText";
import { Sparkline } from "./Sparkline";

interface LiveProvidersTabProps {
  providers: ProviderSnapshot[];
  burnRates: BurnRateStats[];
  expiringQuotas: ExpiringQuotaInfo[];
  resetWatchActive: boolean;
  claudeBridgeInstalled: boolean;
  refreshing: boolean;
  onRefresh: () => void;
  onToggleClaudeBridge: (enabled: boolean) => Promise<void>;
  onJumpToManual: () => void;
}

const SEGMENTS = 20;
const SEGMENT_INDICES = Array.from({ length: SEGMENTS }, (_, i) => i);

function providerIcon(id: string) {
  switch (id) {
    case "codex":
      return <Terminal size={14} />;
    case "claude":
      return <Bot size={14} />;
    default:
      return <Sparkles size={14} />;
  }
}

function shortProviderLabel(p: ProviderSnapshot): string {
  if (p.id === "antigravity") return "Antigravity";
  if (p.id === "codex") return "Codex";
  if (p.id === "claude") return "Claude";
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
}> = React.memo(({ points, accentColor }) => {
  const maxTokens = points.reduce((m, p) => Math.max(m, p.tokens), 0);
  const totalTurns = points.reduce((s, p) => s + p.turns, 0);

  return (
    <div
      className="activity-bars-card"
      style={{ "--bar-accent": accentColor } as React.CSSProperties}
    >
      <div className="activity-bars-head">
        <span className="activity-bars-title">
          <BarChart3 size={11} />
          <span>7-Day Activity</span>
        </span>
        <span className="activity-bars-summary">
          {totalTurns} {totalTurns === 1 ? "turn" : "turns"}
          {maxTokens > 0 ? ` · peak ${formatCompactTokens(maxTokens)}` : ""}
        </span>
      </div>
      <div className="activity-bars-grid">
        {points.map((pt) => {
          const pct =
            maxTokens > 0 && pt.tokens > 0
              ? Math.max(10, Math.round((pt.tokens / maxTokens) * 100))
              : 4;
          const isToday = pt.label === "Today";
          return (
            <div
              key={pt.date}
              className={`activity-bar-col ${isToday ? "is-today" : ""}`}
              title={`${pt.date}: ${formatCompactTokens(pt.tokens)} tokens (${pt.turns} turns)`}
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
}> = React.memo(({ bucket, stats, expiring }) => {
  const pct = Math.max(0, Math.min(100, bucket.remainingFraction * 100));
  const color = getHealthColor(bucket.remainingFraction);
  const litCount = Math.round(bucket.remainingFraction * SEGMENTS);
  const windowLabel =
    bucket.window === "5h"
      ? "5-HOUR WINDOW"
      : bucket.window === "weekly"
        ? "WEEKLY CAP"
        : bucket.window.toUpperCase();

  return (
    <div
      className={`bucket-card ${bucket.expired ? "is-expired" : ""} ${expiring ? "is-expiring-soon" : ""}`}
      style={{ "--bucket-accent": color } as React.CSSProperties}
    >
      <div className="bucket-top">
        <div className="bucket-meta">
          <div className="bucket-pill-row">
            <span className="bucket-window-pill">{windowLabel}</span>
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
          </div>
          <span className="bucket-name">{bucket.name}</span>
        </div>
        <div className="bucket-pct" style={{ color }}>
          {pct.toFixed(pct < 10 ? 1 : 0)}
          <span className="bucket-pct-sym">%</span>
        </div>
      </div>

      <div className="bucket-bar-track" aria-hidden="true">
        {SEGMENT_INDICES.map((idx) => {
          const lit = idx < litCount;
          return (
            <span
              key={idx}
              className={`bucket-seg ${lit ? "is-lit" : ""}`}
              style={
                lit
                  ? {
                      backgroundColor: color,
                      opacity: 0.45 + (0.55 * (idx + 1)) / SEGMENTS,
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
            {stats && stats.percentPerHour > 0.15 ? (
              <span>
                -{stats.percentPerHour.toFixed(1)}%/hr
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

        <div className="bucket-spark-wrap" title="Recent remaining quota trend">
          <Sparkline
            points={
              stats && stats.sparkline.length > 0
                ? stats.sparkline
                : [bucket.remainingFraction, bucket.remainingFraction]
            }
            color={color}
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
}> = React.memo(({ items, filterId, onToggleFilter }) => {
  const nowMs = useWallClockMs();
  const liveItems = items.filter((item) => {
    const ts = Date.parse(item.resetTime);
    return Number.isNaN(ts) || ts > nowMs;
  });
  if (liveItems.length === 0) return null;

  const hasHourlyUrgency = liveItems.some((e) => e.milestoneHour <= 12);

  return (
    <div
      className={`expiring-banner ${hasHourlyUrgency ? "is-hourly" : ""}`}
      role="status"
    >
      <div className="expiring-banner-head">
        <BellRing size={12} />
        <strong>
          {hasHourlyUrgency
            ? "Use Before Reset · Hourly Reminders Active"
            : "Unused Quota · Reset Within 24h"}
        </strong>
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
              onClick={() => onToggleFilter(item.providerId)}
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
  burnRates,
  expiringQuotas,
  resetWatchActive,
  claudeBridgeInstalled,
  refreshing,
  onRefresh,
  onToggleClaudeBridge,
  onJumpToManual,
}) => {
  const [filterId, setFilterId] = useState<string>("all");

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

  const activeExpiring = resetWatchActive ? expiringQuotas : [];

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
      <div className="pulse-strip" role="tablist" aria-label="Provider quick filter">
        {providers.map((p) => {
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
              className={`pulse-card ${isSelected ? "is-selected" : ""}`}
              style={{ "--pulse-accent": p.accentColor } as React.CSSProperties}
              onClick={() => setFilterId(isSelected ? "all" : p.id)}
              title={
                isSelected
                  ? "Click to show all providers"
                  : `Focus ${shortProviderLabel(p)}`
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
            </button>
          );
        })}
      </div>

      {activeExpiring.length > 0 && (
        <ExpiringResetBanner
          items={activeExpiring}
          filterId={filterId}
          onToggleFilter={(pid) =>
            setFilterId((prev) => (prev === pid ? "all" : pid))
          }
        />
      )}

      {filterId !== "all" && (
        <div className="filter-active-bar">
          <span>
            Showing{" "}
            <strong>
              {shortProviderLabel(
                providers.find((p) => p.id === filterId) ?? providers[0],
              )}
            </strong>{" "}
            only
          </span>
          <button
            type="button"
            className="filter-clear-btn"
            onClick={() => setFilterId("all")}
          >
            Show All ({providers.length})
          </button>
        </div>
      )}

      {visibleProviders.map((provider) => {
        const isOk = provider.status === "ok";
        return (
          <section
            key={provider.id}
            className="provider-panel"
            style={{ "--prov-accent": provider.accentColor } as React.CSSProperties}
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
                  <p className="provider-sub">
                    {provider.sourceLabel ?? "Live local telemetry"}
                  </p>
                </div>
              </div>
              <button
                type="button"
                className="mini-action-btn"
                onClick={onRefresh}
                disabled={refreshing}
                title={`Refresh ${provider.name} now`}
              >
                <RefreshCw size={13} className={refreshing ? "spin" : ""} />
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
              <div className="metric-chip-grid">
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
              />
            )}

            {isOk &&
              provider.groups.map((group) => (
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
                  <div className="bucket-list">
                    {group.buckets.map((bucket) => (
                      <BucketCard
                        key={bucket.id}
                        bucket={bucket}
                        stats={burnMap.get(bucket.id)}
                        expiring={expiringMap.get(bucket.id)}
                      />
                    ))}
                  </div>
                </div>
              ))}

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
    </div>
  );
};
