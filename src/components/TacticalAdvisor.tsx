import React, { useMemo } from "react";
import {
  ArrowRight,
  Copy,
  Flame,
  ShieldCheck,
  WifiOff,
  Zap,
} from "lucide-react";
import type {
  BurnRateStats,
  ExpiringQuotaInfo,
  ProviderMeta,
  ProviderSnapshot,
} from "../types";
import {
  computeSafePacePctPerHr,
  formatHoursShort,
  getProviderMeta,
  isUsageLimit,
  usableReadings,
} from "../utils/format";
import { CountdownText, useMinuteClockMs } from "./ClockText";

interface TacticalAdvisorProps {
  providers: ProviderSnapshot[];
  providerCatalog?: ProviderMeta[];
  burnRates: BurnRateStats[];
  expiringQuotas: ExpiringQuotaInfo[];
  warnThresholdPct: number;
  resetMinRemainingPct: number;
  activeFilterId: string;
  onFocusProvider: (providerId: string) => void;
  onJumpToManual?: () => void;
  onCopyStatus?: (summary: string) => void;
}

interface Advice {
  tone: "amber" | "cyan" | "emerald" | "muted";
  badge: string;
  headline: string;
  detail: string;
  countdownIso?: string;
  targetProviderId: string | null;
  targetIsManual?: boolean;
}

function shortName(
  catalog: ProviderMeta[] | undefined,
  id: string,
  fallback: string,
): string {
  const meta = getProviderMeta(catalog, id, fallback);
  return id === "antigravity" ? meta.name : meta.shortName;
}

export const TacticalAdvisor: React.FC<TacticalAdvisorProps> = React.memo(
  ({
    providers,
    providerCatalog,
    burnRates,
    expiringQuotas,
    warnThresholdPct,
    resetMinRemainingPct,
    activeFilterId,
    onFocusProvider,
    onJumpToManual,
    onCopyStatus,
  }) => {
    const nowMs = useMinuteClockMs();

    const scopedProviders = useMemo(() => {
      if (activeFilterId === "all") return providers;
      const matched = providers.filter((p) => p.id === activeFilterId);
      return matched.length > 0 ? matched : providers;
    }, [providers, activeFilterId]);

    const advice = useMemo<Advice | null>(() => {
      const burnMap = new Map(burnRates.map((b) => [b.bucketId, b]));
      const minExpPct = Math.max(1, resetMinRemainingPct);

      // Priority 1: Unused weekly/long-window or Vault credits expiring inside lead window.
      // Evaluated even when live CLI providers are offline so Vault alerts stay visible.
      const liveExpiring = expiringQuotas
        .filter((e) => {
          if (
            activeFilterId !== "all" &&
            !e.providerId.startsWith("manual:") &&
            e.providerId !== activeFilterId
          ) {
            return false;
          }
          const ts = Date.parse(e.resetTime);
          return (
            e.remainingPct >= minExpPct && (Number.isNaN(ts) || ts > nowMs)
          );
        })
        .sort((a, b) => {
          const secsA = Math.max(1800, (Date.parse(a.resetTime) - nowMs) / 1000);
          const secsB = Math.max(1800, (Date.parse(b.resetTime) - nowMs) / 1000);
          return b.remainingPct / (secsB / 3600) - a.remainingPct / (secsA / 3600);
        });

      if (liveExpiring.length > 0) {
        const top = liveExpiring[0];
        const isManual = top.providerId.startsWith("manual:");
        const bucketTag = top.bucketName.toLowerCase().includes("week")
          ? "weekly"
          : top.groupName;
        return {
          tone: "amber",
          badge: "BURN FIRST",
          headline: isManual
            ? `${top.providerName} (${top.bucketName})`
            : `${shortName(providerCatalog, top.providerId, top.providerName)} ${top.remainingPct}%`,
          detail: isManual ? "Resets in " : `${bucketTag} resets in `,
          countdownIso: top.resetTime,
          targetProviderId: isManual ? null : top.providerId,
          targetIsManual: isManual,
        };
      }

      if (scopedProviders.length === 0) return null;

      const healthy = scopedProviders.filter((p) => p.status === "ok");
      if (healthy.length === 0) {
        return {
          tone: "muted",
          badge: "OFFLINE",
          headline:
            activeFilterId === "all"
              ? "No live providers reachable"
              : `${shortName(providerCatalog, activeFilterId, activeFilterId)} is offline`,
          detail: "Verify CLI login or path in Settings",
          targetProviderId: activeFilterId === "all" ? null : activeFilterId,
        };
      }

      // Context-aware mode when a single provider is focused
      if (activeFilterId !== "all" && healthy.length === 1) {
        const p = healthy[0];
        const buckets = usableReadings(p).filter(isUsageLimit);
        if (buckets.length === 0) {
          return {
            tone: "emerald",
            badge: "FOCUSED",
            headline: shortName(providerCatalog, p.id, p.name),
            detail: p.badge ?? "Active · click to show all",
            targetProviderId: p.id,
          };
        }
        const tightest = buckets.reduce((a, b) =>
          a.remainingFraction <= b.remainingFraction ? a : b,
        );
        const hrsLeft = tightest.resetTime
          ? (Date.parse(tightest.resetTime) - nowMs) / 3_600_000
          : null;
        const safePace = computeSafePacePctPerHr(
          tightest.remainingFraction,
          hrsLeft,
        );
        const stats = burnMap.get(tightest.id);
        const remPct = Math.round(tightest.remainingFraction * 100);
        if (remPct <= warnThresholdPct) {
          return {
            tone: "amber",
            badge: "LOW RESERVE",
            headline: `${shortName(providerCatalog, p.id, p.name)} ${tightest.window} at ${remPct}%`,
            detail:
              stats && stats.estimatedHoursLeft !== null
                ? `~${formatHoursShort(stats.estimatedHoursLeft)} left at current pace`
                : "Click to show all agents",
            targetProviderId: p.id,
          };
        }
        return {
          tone: "emerald",
          badge: "SAFE PACE",
          headline: `${shortName(providerCatalog, p.id, p.name)} ${remPct}% min`,
          detail:
            safePace !== null
              ? `Up to ${safePace.toFixed(1)}%/h until ${tightest.window} reset`
              : "Healthy reserve · click to show all",
          targetProviderId: p.id,
        };
      }

      // Multi-provider mode: compute each healthy provider's minimum active remaining fraction
      const reserves = healthy
        .map((p) => {
          const active = usableReadings(p).filter(isUsageLimit);
          if (active.length === 0) return null;
          const minFrac = active.reduce(
            (acc, b) => Math.min(acc, b.remainingFraction),
            1,
          );
          return { provider: p, minFrac };
        })
        .filter(
          (x): x is { provider: ProviderSnapshot; minFrac: number } =>
            x !== null,
        )
        .sort((a, b) => b.minFrac - a.minFrac);

      const lowFrac = Math.max(0.05, Math.min(0.9, warnThresholdPct / 100));

      // Priority 2: Hot burn rate or low quota on one provider while another has headroom
      for (const p of healthy) {
        for (const b of usableReadings(p)) {
          if (!isUsageLimit(b)) continue;
          const stats = burnMap.get(b.id);
          const isHot =
            stats &&
            stats.percentPerHour > 0.5 &&
            stats.estimatedHoursLeft !== null &&
            stats.estimatedHoursLeft < 2.2;
          const isLow = b.remainingFraction <= lowFrac;
          if ((isHot || isLow) && reserves.length > 0) {
            const alt = reserves.find(
              (r) => r.provider.id !== p.id && r.minFrac >= 0.45,
            );
            if (alt) {
              const reason =
                isHot && stats?.estimatedHoursLeft !== null
                  ? `${shortName(providerCatalog, p.id, p.name)} -${stats!.percentPerHour.toFixed(1)}%/hr (~${formatHoursShort(stats!.estimatedHoursLeft)} left)`
                  : `${shortName(providerCatalog, p.id, p.name)} at ${Math.round(b.remainingFraction * 100)}%`;
              return {
                tone: "cyan",
                badge: "SWITCH TO",
                headline: `${shortName(providerCatalog, alt.provider.id, alt.provider.name)} (${Math.round(alt.minFrac * 100)}%)`,
                detail: reason,
                targetProviderId: alt.provider.id,
              };
            }
          }
        }
      }

      // Priority 3: Nominal — point to strongest reserve
      if (reserves.length > 0) {
        const best = reserves[0];
        const usedUp = healthy
          .flatMap((p) => p.groups)
          .find((g) =>
            g.buckets.some((b) => isUsageLimit(b) && b.remainingFraction < 0.005),
          );
        return {
          tone: "emerald",
          badge: "OPTIMAL",
          headline: `${shortName(providerCatalog, best.provider.id, best.provider.name)} leads`,
          detail: `${Math.round(best.minFrac * 100)}% reserve · ${usedUp ? `${usedUp.name.replace(/ \(.*\)$/, "")} used up` : "all agents healthy"}`,
          targetProviderId: best.provider.id,
        };
      }

      return null;
    }, [
      scopedProviders,
      providerCatalog,
      burnRates,
      expiringQuotas,
      nowMs,
      activeFilterId,
      warnThresholdPct,
      resetMinRemainingPct,
    ]);

    if (!advice) return null;

    const icon =
      advice.tone === "amber" ? (
        <Flame size={12} />
      ) : advice.tone === "cyan" ? (
        <Zap size={12} />
      ) : advice.tone === "emerald" ? (
        <ShieldCheck size={12} />
      ) : (
        <WifiOff size={12} />
      );

    const clickable =
      advice.targetProviderId !== null ||
      Boolean(advice.targetIsManual && onJumpToManual);
    const isFocused =
      advice.targetProviderId !== null &&
      activeFilterId === advice.targetProviderId;

    const buildStatusLine = () => {
      const parts = providers
        .filter((p) => p.status === "ok")
        .map((p) => {
          const buckets = usableReadings(p).filter(isUsageLimit);
          if (buckets.length === 0) return `${shortName(providerCatalog, p.id, p.name)}: OK`;
          const min = Math.round(
            buckets.reduce((m, b) => Math.min(m, b.remainingFraction), 1) * 100,
          );
          return `${shortName(providerCatalog, p.id, p.name)}: ${min}%`;
        });
      return `AI Arsenal — ${parts.join(" · ")} (${advice.badge}: ${advice.headline})`;
    };

    return (
      <div className={`advisor-row is-${advice.tone} ${isFocused ? "is-focused" : ""}`}>
        <button
          type="button"
          className="advisor-main-btn"
          disabled={!clickable}
          onClick={() => {
            if (advice.targetIsManual && onJumpToManual) {
              onJumpToManual();
            } else if (advice.targetProviderId) {
              onFocusProvider(advice.targetProviderId);
            }
          }}
          title={
            clickable
              ? isFocused
                ? "Click to show all providers"
                : `Focus ${advice.headline}`
              : undefined
          }
        >
          <span className="advisor-badge">
            {icon}
            <span>{advice.badge}</span>
          </span>
          <span className="advisor-copy">
            <strong>{advice.headline}</strong>
            <span className="advisor-sep">·</span>
            <span className="advisor-detail">
              {advice.detail}
              {advice.countdownIso && (
                <CountdownText isoTime={advice.countdownIso} compact />
              )}
            </span>
          </span>
          {clickable && <ArrowRight size={11} className="advisor-arrow" />}
        </button>

        {onCopyStatus && (
          <button
            type="button"
            className="advisor-copy-btn"
            onClick={() => onCopyStatus(buildStatusLine())}
            title="Copy live quota summary"
            aria-label="Copy live quota summary"
          >
            <Copy size={11} />
          </button>
        )}
      </div>
    );
  },
);
