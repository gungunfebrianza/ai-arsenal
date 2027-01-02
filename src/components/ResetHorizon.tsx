import React, { useMemo, useState } from "react";
import { ChevronDown, ChevronRight, Clock } from "lucide-react";
import type { ManualService, ProviderMeta, ProviderSnapshot } from "../types";
import {
  formatLocalResetClock,
  getProviderMeta,
  getServiceResetAt,
  hasReading,
  isLongResetWindow,
} from "../utils/format";
import { CountdownText, useMinuteClockMs } from "./ClockText";

interface ResetHorizonProps {
  providers: ProviderSnapshot[];
  providerCatalog?: ProviderMeta[];
  manualServices?: ManualService[];
  resetMinRemainingPct?: number;
  onFocusProvider: (providerId: string) => void;
  onJumpToManual?: () => void;
}

interface HorizonNode {
  id: string;
  providerId: string;
  isManual: boolean;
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

// 3-lane vertical stagger offsets so clustered 5h dots never collide
const LANE_OFFSETS = [0, -6, 6];

export const ResetHorizon: React.FC<ResetHorizonProps> = React.memo(
  ({
    providers,
    providerCatalog,
    manualServices = [],
    resetMinRemainingPct = 1,
    onFocusProvider,
    onJumpToManual,
  }) => {
    const nowMs = useMinuteClockMs();
    const [hoveredId, setHoveredId] = useState<string | null>(null);
    const [collapsed, setCollapsed] = useState<boolean>(() => {
      try {
        return window.localStorage.getItem("arsenal:horizon-collapsed") === "1";
      } catch {
        return false;
      }
    });

    const toggleCollapsed = () => {
      setCollapsed((prev) => {
        const next = !prev;
        try {
          window.localStorage.setItem("arsenal:horizon-collapsed", next ? "1" : "0");
        } catch {
          // ignore
        }
        return next;
      });
    };

    const nodes = useMemo<HorizonNode[]>(() => {
      const minUrgentPct = Math.max(1, resetMinRemainingPct);
      const raw: Omit<HorizonNode, "rowOffset">[] = [];
      for (const p of providers) {
        if (p.status !== "ok") continue;
        const short = getProviderMeta(providerCatalog, p.id, p.name).shortName;

        for (const g of p.groups) {
          for (const b of g.buckets) {
            if (!hasReading(b) || !b.resetTime) continue;
            const ts = Date.parse(b.resetTime);
            if (Number.isNaN(ts)) continue;
            const secsLeft = Math.floor((ts - nowMs) / 1000);
            if (secsLeft <= 0) continue;

            const remainingPct = Math.round(
              Math.max(0, Math.min(1, b.remainingFraction)) * 100,
            );
            const isLong = isLongResetWindow(b);
            const isUrgentUnused =
              isLong && secsLeft <= 86_400 && remainingPct >= minUrgentPct;

            raw.push({
              id: b.id,
              providerId: p.id,
              isManual: false,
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

      // Include Manual Services that have an explicit scheduled reset (`resetAt` or `nextResetAt`)
      for (const svc of manualServices) {
        const effectiveResetAt = getServiceResetAt(svc);
        if (!effectiveResetAt) continue;
        const ts = Date.parse(effectiveResetAt);
        if (Number.isNaN(ts)) continue;
        const secsLeft = Math.floor((ts - nowMs) / 1000);
        if (secsLeft <= 0 || secsLeft > MAX_HORIZON_SECS) continue;

        const ratio = Math.max(
          0,
          Math.min(1, svc.currentValue / Math.max(1, svc.maxValue)),
        );
        const remRatio = svc.displayMode === "remaining" ? ratio : 1 - ratio;
        const remainingPct = Math.round(remRatio * 100);
        const leadSecs = Math.max(24, svc.reminderLeadHours || 24) * 3_600;
        const isUrgentUnused =
          (svc.remindBeforeReset ?? true) &&
          secsLeft <= leadSecs &&
          remainingPct >= minUrgentPct;

        raw.push({
          id: `manual:${svc.id}`,
          providerId: svc.id,
          isManual: true,
          providerShort: svc.name.slice(0, 12),
          windowLabel:
            svc.resetCadence === "monthly"
              ? "Mo"
              : svc.resetCadence === "weekly"
                ? "Wk"
                : svc.resetCadence === "daily"
                  ? "1d"
                  : "Vault",
          accentColor: svc.accentColor,
          remainingPct,
          resetTime: effectiveResetAt,
          secsLeft,
          posPct: logPositionPct(secsLeft),
          isUrgentUnused,
        });
      }

      raw.sort((a, b) => a.posPct - b.posPct);

      // Greedy 3-lane packing so clustered dots near 5h stay cleanly separated
      const laneLastX = [-100, -100, -100];
      return raw.map((item) => {
        let bestLane = 0;
        let bestClearance = -Infinity;
        for (let lane = 0; lane < LANE_OFFSETS.length; lane++) {
          const clearance = item.posPct - laneLastX[lane];
          if (clearance >= 5.5) {
            bestLane = lane;
            break;
          }
          if (clearance > bestClearance) {
            bestClearance = clearance;
            bestLane = lane;
          }
        }
        laneLastX[bestLane] = item.posPct;
        return { ...item, rowOffset: LANE_OFFSETS[bestLane] };
      });
    }, [providers, providerCatalog, manualServices, resetMinRemainingPct, nowMs]);

    if (nodes.length === 0) return null;

    const activeNode =
      (hoveredId ? nodes.find((n) => n.id === hoveredId) : null) ?? nodes[0];

    return (
      <div className={`horizon-card ${collapsed ? "is-collapsed" : ""}`}>
        <div className="horizon-head">
          <button
            type="button"
            className="horizon-toggle-btn"
            onClick={toggleCollapsed}
            aria-expanded={!collapsed}
            title={collapsed ? "Expand reset timeline" : "Collapse reset timeline"}
          >
            {collapsed ? <ChevronRight size={11} /> : <ChevronDown size={11} />}
            <Clock size={10} />
            <span>Reset Horizon</span>
            {collapsed && <span className="horizon-count">{nodes.length}</span>}
          </button>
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

        {!collapsed && (
          <>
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
                    className={`horizon-node-hit ${isHovered ? "is-hovered" : ""} ${node.isUrgentUnused ? "is-urgent" : ""}`}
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
                      if (node.isManual) {
                        onJumpToManual?.();
                      } else {
                        onFocusProvider(node.providerId);
                      }
                    }}
                    aria-label={`${node.providerShort} ${node.windowLabel} resets ${formatLocalResetClock(node.resetTime)}`}
                  >
                    <span className="horizon-node-dot" />
                  </button>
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
          </>
        )}
      </div>
    );
  },
);
