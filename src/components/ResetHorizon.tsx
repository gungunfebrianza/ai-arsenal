import React, { useMemo, useState } from "react";
import { Clock } from "lucide-react";
import type { ManualService, ProviderSnapshot } from "../types";
import { formatLocalResetClock } from "../utils/format";
import { CountdownText, useMinuteClockMs } from "./ClockText";

interface ResetHorizonProps {
  providers: ProviderSnapshot[];
  manualServices?: ManualService[];
  onFocusProvider: (providerId: string) => void;
  onJumpToManual?: () => void;
}

interface HorizonNode {
  id: string;
  providerId: string;
  providerShort: string;
  windowLabel: string;
  accentColor: string;
  remainingPct: number;
  resetTime: string;
  secsLeft: number;
  posPct: number;
  rowOffset: number;
  isUrgentUnused: boolean;
}

const MAX_HORIZON_SECS = 7 * 86_400;

function logPositionPct(secs: number): number {
  const clamped = Math.max(60, Math.min(MAX_HORIZON_SECS, secs));
  const raw = Math.log1p(clamped / 900) / Math.log1p(MAX_HORIZON_SECS / 900);
  return Math.max(3, Math.min(97, raw * 100));
}

const TICKS = [
  { label: "Now", secs: 0, pct: 0 },
  { label: "5h", secs: 5 * 3600, pct: logPositionPct(5 * 3600) },
  { label: "24h", secs: 24 * 3600, pct: logPositionPct(24 * 3600) },
  { label: "7d", secs: MAX_HORIZON_SECS, pct: 100 },
];

export const ResetHorizon: React.FC<ResetHorizonProps> = React.memo(
  ({ providers, manualServices = [], onFocusProvider, onJumpToManual }) => {
    const nowMs = useMinuteClockMs();
    const [hoveredId, setHoveredId] = useState<string | null>(null);

    const nodes = useMemo<HorizonNode[]>(() => {
      const raw: Omit<HorizonNode, "rowOffset">[] = [];
      for (const p of providers) {
        if (p.status !== "ok") continue;
        const short =
          p.id === "antigravity"
            ? "AGY"
            : p.id === "codex"
              ? "Codex"
              : p.id === "claude"
                ? "Claude"
                : p.name;

        for (const g of p.groups) {
          for (const b of g.buckets) {
            if (b.expired || !b.resetTime) continue;
            const ts = Date.parse(b.resetTime);
            if (Number.isNaN(ts)) continue;
            const secsLeft = Math.floor((ts - nowMs) / 1000);
            if (secsLeft <= 0) continue;

            const remainingPct = Math.round(
              Math.max(0, Math.min(1, b.remainingFraction)) * 100,
            );
            const isLong =
              b.window === "weekly" || b.window === "monthly" || b.window === "7d";
            const isUrgentUnused =
              isLong && secsLeft <= 86_400 && remainingPct >= 10;

            raw.push({
              id: b.id,
              providerId: p.id,
              providerShort: short,
              windowLabel: b.window === "weekly" ? "Wk" : b.window,
              accentColor: p.accentColor,
              remainingPct,
              resetTime: b.resetTime,
              secsLeft,
              posPct: logPositionPct(secsLeft),
              isUrgentUnused,
            });
          }
        }
      }

      for (const svc of manualServices) {
        if (!svc.resetAt) continue;
        const ts = Date.parse(svc.resetAt);
        if (Number.isNaN(ts)) continue;
        const secsLeft = Math.floor((ts - nowMs) / 1000);
        if (secsLeft <= 0 || secsLeft > MAX_HORIZON_SECS) continue;
        const safeMax = Math.max(1, svc.maxValue);
        const ratio = Math.max(0, Math.min(1, svc.currentValue / safeMax));
        const remRatio = svc.displayMode === "used" ? 1 - ratio : ratio;
        const remainingPct = Math.round(remRatio * 100);
        const leadSecs = Math.max(24, svc.reminderLeadHours || 24) * 3_600;
        const isUrgentUnused =
          svc.remindBeforeReset && secsLeft <= leadSecs && remainingPct >= 10;

        raw.push({
          id: `manual:${svc.id}`,
          providerId: `manual:${svc.id}`,
          providerShort: svc.name,
          windowLabel: "Vault",
          accentColor: svc.accentColor,
          remainingPct,
          resetTime: svc.resetAt,
          secsLeft,
          posPct: logPositionPct(secsLeft),
          isUrgentUnused,
        });
      }

      raw.sort((a, b) => a.posPct - b.posPct);

      // Gently stagger dots vertically if two sit within 4.5% horizontally
      return raw.map((item, idx) => {
        let rowOffset = 0;
        if (idx > 0 && Math.abs(item.posPct - raw[idx - 1].posPct) < 4.5) {
          rowOffset = idx % 2 === 1 ? -4 : 4;
        }
        return { ...item, rowOffset };
      });
    }, [providers, manualServices, nowMs]);

    if (nodes.length === 0) return null;

    const activeNode =
      (hoveredId ? nodes.find((n) => n.id === hoveredId) : null) ?? nodes[0];

    return (
      <div className="horizon-card">
        <div className="horizon-head">
          <span className="horizon-title">
            <Clock size={10} />
            <span>Reset Horizon</span>
          </span>
          <span className="horizon-readout">
            <span
              className="horizon-readout-dot"
              style={{ backgroundColor: activeNode.accentColor }}
            />
            <strong>
              {activeNode.providerShort} {activeNode.windowLabel}
            </strong>
            <span className="horizon-readout-pct">
              {activeNode.remainingPct}%
            </span>
            <span className="horizon-readout-time">
              {hoveredId ? (
                formatLocalResetClock(activeNode.resetTime)
              ) : (
                <>
                  in <CountdownText isoTime={activeNode.resetTime} compact />
                </>
              )}
            </span>
          </span>
        </div>

        <div className="horizon-track">
          <div className="horizon-rail" />
          <div
            className="horizon-zone-24h"
            style={{ width: `${TICKS[2].pct}%` }}
            aria-hidden="true"
          />
          {TICKS.slice(1, -1).map((tick) => (
            <span
              key={tick.label}
              className="horizon-tick-mark"
              style={{ left: `${tick.pct}%` }}
            />
          ))}
          {nodes.map((node) => {
            const isHovered = hoveredId === node.id;
            return (
              <button
                key={node.id}
                type="button"
                className={`horizon-node ${isHovered ? "is-hovered" : ""} ${node.isUrgentUnused ? "is-urgent" : ""}`}
                style={
                  {
                    left: `${node.posPct}%`,
                    transform: `translate(-50%, calc(-50% + ${node.rowOffset}px))`,
                    "--node-color": node.accentColor,
                  } as React.CSSProperties
                }
                onMouseEnter={() => setHoveredId(node.id)}
                onMouseLeave={() => setHoveredId(null)}
                onFocus={() => setHoveredId(node.id)}
                onBlur={() => setHoveredId(null)}
                onClick={() => {
                  if (node.providerId.startsWith("manual:")) {
                    onJumpToManual?.();
                  } else {
                    onFocusProvider(node.providerId);
                  }
                }}
                aria-label={`${node.providerShort} ${node.windowLabel} resets ${formatLocalResetClock(node.resetTime)}`}
              />
            );
          })}
        </div>

        <div className="horizon-labels" aria-hidden="true">
          {TICKS.map((tick) => (
            <span
              key={tick.label}
              className="horizon-tick-label"
              style={{
                left: `${tick.pct}%`,
                transform:
                  tick.pct === 0
                    ? "translateX(0)"
                    : tick.pct === 100
                      ? "translateX(-100%)"
                      : "translateX(-50%)",
              }}
            >
              {tick.label}
            </span>
          ))}
        </div>
      </div>
    );
  },
);
