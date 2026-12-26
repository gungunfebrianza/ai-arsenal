import React, { useMemo } from "react";
import { ArrowRight, Flame, ShieldCheck, WifiOff, Zap } from "lucide-react";
import type {
  BurnRateStats,
  ExpiringQuotaInfo,
  ProviderSnapshot,
} from "../types";
import { formatHoursShort } from "../utils/format";
import { CountdownText, useMinuteClockMs } from "./ClockText";

interface TacticalAdvisorProps {
  providers: ProviderSnapshot[];
  burnRates: BurnRateStats[];
  expiringQuotas: ExpiringQuotaInfo[];
  activeFilterId: string;
  onFocusProvider: (providerId: string) => void;
  onJumpToManual?: () => void;
}

interface Advice {
  tone: "amber" | "cyan" | "emerald" | "muted";
  badge: string;
  headline: string;
  detail: string;
  countdownIso?: string;
  targetProviderId: string | null;
}

function shortName(id: string, fallback: string): string {
  if (id === "antigravity") return "Antigravity";
  if (id === "codex") return "Codex";
  if (id === "claude") return "Claude";
  return fallback;
}

export const TacticalAdvisor: React.FC<TacticalAdvisorProps> = React.memo(
  ({
    providers,
    burnRates,
    expiringQuotas,
    activeFilterId,
    onFocusProvider,
    onJumpToManual,
  }) => {
    const nowMs = useMinuteClockMs();

    const advice = useMemo<Advice | null>(() => {
      // Priority 1: Unused weekly/long-window or Vault credits expiring inside lead window
      // Evaluated even when live CLI providers are offline so Flow/Higgsfield alerts stay visible
      const liveExpiring = expiringQuotas
        .filter((e) => {
          const ts = Date.parse(e.resetTime);
          return (
            e.remainingPct >= 10 && (Number.isNaN(ts) || ts > nowMs)
          );
        })
        .sort((a, b) => {
          const hrsA = Math.max(0.5, a.secsUntilReset / 3600);
          const hrsB = Math.max(0.5, b.secsUntilReset / 3600);
          return b.remainingPct / hrsB - a.remainingPct / hrsA;
        });

      if (liveExpiring.length > 0) {
        const top = liveExpiring[0];
        const isManual = top.providerId.startsWith("manual:");
        return {
          tone: "amber",
          badge: "BURN FIRST",
          headline: isManual
            ? `${top.providerName} (${top.bucketName})`
            : `${shortName(top.providerId, top.providerName)} ${top.remainingPct}%`,
          detail: "Resets in ",
          countdownIso: top.resetTime,
          targetProviderId: top.providerId,
        };
      }

      if (providers.length === 0) return null;

      const healthy = providers.filter((p) => p.status === "ok");
      if (healthy.length === 0) {
        return {
          tone: "muted",
          badge: "OFFLINE",
          headline: "No live providers reachable",
          detail: "Verify CLI logins or paths in Settings",
          targetProviderId: null,
        };
      }

      const burnMap = new Map(burnRates.map((b) => [b.bucketId, b]));

      // Compute each healthy provider's minimum active remaining fraction
      const reserves = healthy
        .map((p) => {
          const active = p.groups
            .flatMap((g) => g.buckets)
            .filter((b) => !b.expired);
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

      // Priority 2: Hot burn rate or low quota on one provider while another has headroom
      for (const p of healthy) {
        for (const g of p.groups) {
          for (const b of g.buckets) {
            if (b.expired) continue;
            const stats = burnMap.get(b.id);
            const isHot =
              stats &&
              stats.percentPerHour > 0.5 &&
              stats.estimatedHoursLeft !== null &&
              stats.estimatedHoursLeft < 2.2;
            const isLow = b.remainingFraction < 0.22;
            if ((isHot || isLow) && reserves.length > 0) {
              const alt = reserves.find(
                (r) => r.provider.id !== p.id && r.minFrac >= 0.45,
              );
              if (alt) {
                const reason =
                  isHot && stats?.estimatedHoursLeft !== null
                    ? `${shortName(p.id, p.name)} -${stats!.percentPerHour.toFixed(1)}%/hr (~${formatHoursShort(stats!.estimatedHoursLeft)} left)`
                    : `${shortName(p.id, p.name)} at ${Math.round(b.remainingFraction * 100)}%`;
                return {
                  tone: "cyan",
                  badge: "SWITCH TO",
                  headline: `${shortName(alt.provider.id, alt.provider.name)} (${Math.round(alt.minFrac * 100)}%)`,
                  detail: reason,
                  targetProviderId: alt.provider.id,
                };
              }
            }
          }
        }
      }

      // Priority 3: Nominal — point to strongest reserve
      if (reserves.length > 0) {
        const best = reserves[0];
        return {
          tone: "emerald",
          badge: "OPTIMAL",
          headline: `${shortName(best.provider.id, best.provider.name)} leads`,
          detail: `${Math.round(best.minFrac * 100)}% reserve · all agents healthy`,
          targetProviderId: best.provider.id,
        };
      }

      return null;
    }, [providers, burnRates, expiringQuotas, nowMs]);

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

    const clickable = advice.targetProviderId !== null;
    const isFocused =
      clickable && activeFilterId === advice.targetProviderId;

    return (
      <button
        type="button"
        className={`advisor-pill is-${advice.tone} ${isFocused ? "is-focused" : ""}`}
        disabled={!clickable}
        onClick={() => {
          if (advice.targetProviderId) {
            if (advice.targetProviderId.startsWith("manual:")) {
              onJumpToManual?.();
            } else {
              onFocusProvider(advice.targetProviderId);
            }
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
    );
  },
);
