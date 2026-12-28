import React, { useCallback, useRef, useState } from "react";

interface DualRangeBarProps {
  criticalPct: number;
  warnPct: number;
  min?: number;
  max?: number;
  disabled?: boolean;
  onChange: (nextCrit: number, nextWarn: number) => void;
  onCommit: (finalCrit: number, finalWarn: number) => void;
}

type ActiveHandle = "crit" | "warn" | null;

/**
 * Unified 0%–100% alert threshold rail displaying Critical (red), Warning (amber),
 * and Healthy (emerald) zones on a single proportional scale so Critical never
 * visually appears wider than Warning.
 */
export const DualRangeBar: React.FC<DualRangeBarProps> = React.memo(
  ({
    criticalPct,
    warnPct,
    min = 1,
    max = 95,
    disabled = false,
    onChange,
    onCommit,
  }) => {
    const safeWarn = Math.max(min + 1, Math.min(max, warnPct));
    const safeCrit = Math.max(min, Math.min(safeWarn - 1, criticalPct));

    const railRef = useRef<HTMLDivElement>(null);
    const [active, setActive] = useState<ActiveHandle>(null);
    const latestRef = useRef({ crit: safeCrit, warn: safeWarn });
    latestRef.current = { crit: safeCrit, warn: safeWarn };

    const pctFromClientX = useCallback(
      (clientX: number) => {
        const el = railRef.current;
        if (!el) return safeWarn;
        const rect = el.getBoundingClientRect();
        const ratio = Math.max(
          0,
          Math.min(1, (clientX - rect.left) / Math.max(1, rect.width)),
        );
        return Math.max(min, Math.min(max, Math.round(ratio * 100)));
      },
      [max, min, safeWarn],
    );

    const applyValue = useCallback(
      (handle: "crit" | "warn", rawVal: number) => {
        const cur = latestRef.current;
        // Enforce at least 1% separation so handles never permanently stack & lock at max
        if (handle === "crit") {
          const nextCrit = Math.max(min, Math.min(cur.warn - 1, rawVal));
          latestRef.current = { crit: nextCrit, warn: cur.warn };
          onChange(nextCrit, cur.warn);
        } else {
          const nextWarn = Math.max(cur.crit + 1, Math.min(max, rawVal));
          latestRef.current = { crit: cur.crit, warn: nextWarn };
          onChange(cur.crit, nextWarn);
        }
      },
      [max, min, onChange],
    );

    const startDrag = (
      handle: "crit" | "warn",
      e: React.PointerEvent<HTMLElement>,
    ) => {
      if (disabled || e.button !== 0) return;
      e.stopPropagation();
      (e.currentTarget as HTMLElement).setPointerCapture(e.pointerId);
      setActive(handle);
      applyValue(handle, pctFromClientX(e.clientX));
    };

    const handleRailDown = (e: React.PointerEvent<HTMLDivElement>) => {
      if (disabled || e.button !== 0) return;
      const clicked = pctFromClientX(e.clientX);
      const distCrit = Math.abs(clicked - safeCrit);
      const distWarn = Math.abs(clicked - safeWarn);
      const chosen: "crit" | "warn" =
        distCrit < distWarn || (distCrit === distWarn && clicked < safeCrit)
          ? "crit"
          : "warn";
      e.currentTarget.setPointerCapture(e.pointerId);
      setActive(chosen);
      applyValue(chosen, clicked);
    };

    const handleMove = (e: React.PointerEvent<HTMLElement>) => {
      if (!active || disabled) return;
      applyValue(active, pctFromClientX(e.clientX));
    };

    const handleUp = (e: React.PointerEvent<HTMLElement>) => {
      if (!active) return;
      try {
        (e.currentTarget as HTMLElement).releasePointerCapture(e.pointerId);
      } catch {
        // ignore
      }
      setActive(null);
      onCommit(latestRef.current.crit, latestRef.current.warn);
    };

    const handleKey = (
      handle: "crit" | "warn",
      e: React.KeyboardEvent<HTMLButtonElement>,
    ) => {
      if (disabled) return;
      const step = e.shiftKey ? 5 : 1;
      let delta = 0;
      if (e.key === "ArrowRight" || e.key === "ArrowUp") delta = step;
      if (e.key === "ArrowLeft" || e.key === "ArrowDown") delta = -step;
      if (delta === 0) return;
      e.preventDefault();
      const cur = handle === "crit" ? safeCrit : safeWarn;
      const next = cur + delta;
      applyValue(handle, next);
      onCommit(latestRef.current.crit, latestRef.current.warn);
    };

    return (
      <div className={`dual-range ${disabled ? "is-disabled" : ""}`}>
        <div
          ref={railRef}
          className="dual-range-rail"
          onPointerDown={handleRailDown}
          onPointerMove={handleMove}
          onPointerUp={handleUp}
          onPointerCancel={handleUp}
        >
          <div
            className="dual-range-zone is-crit"
            style={{ left: "0%", width: `${safeCrit}%` }}
          />
          <div
            className="dual-range-zone is-warn"
            style={{
              left: `${safeCrit}%`,
              width: `${Math.max(0, safeWarn - safeCrit)}%`,
            }}
          />
          <div
            className="dual-range-zone is-ok"
            style={{
              left: `${safeWarn}%`,
              width: `${Math.max(0, 100 - safeWarn)}%`,
            }}
          />

          <button
            type="button"
            role="slider"
            disabled={disabled}
            aria-label="Critical alert threshold"
            aria-valuemin={min}
            aria-valuemax={safeWarn - 1}
            aria-valuenow={safeCrit}
            className={`dual-range-thumb is-crit ${active === "crit" ? "is-active" : ""}`}
            style={{
              left: `${safeCrit}%`,
              zIndex: active === "crit" || safeCrit >= max - 5 ? 4 : 2,
            }}
            onPointerDown={(e) => startDrag("crit", e)}
            onPointerMove={handleMove}
            onPointerUp={handleUp}
            onPointerCancel={handleUp}
            onKeyDown={(e) => handleKey("crit", e)}
            title={`Critical ≤ ${safeCrit}%`}
          >
            <span className="dual-range-pip" />
          </button>

          <button
            type="button"
            role="slider"
            disabled={disabled}
            aria-label="Warning alert threshold"
            aria-valuemin={safeCrit + 1}
            aria-valuemax={max}
            aria-valuenow={safeWarn}
            className={`dual-range-thumb is-warn ${active === "warn" ? "is-active" : ""}`}
            style={{
              left: `${safeWarn}%`,
              zIndex: active === "warn" ? 4 : 3,
            }}
            onPointerDown={(e) => startDrag("warn", e)}
            onPointerMove={handleMove}
            onPointerUp={handleUp}
            onPointerCancel={handleUp}
            onKeyDown={(e) => handleKey("warn", e)}
            title={`Warning ≤ ${safeWarn}%`}
          >
            <span className="dual-range-pip" />
          </button>
        </div>

        <div className="dual-range-legend">
          <span className="dual-legend-item is-crit">
            Critical &le; {safeCrit}%
          </span>
          <span className="dual-legend-item is-warn">
            Warn &le; {safeWarn}%
          </span>
          <span className="dual-legend-item is-ok">
            Healthy &gt; {safeWarn}%
          </span>
        </div>
      </div>
    );
  },
);
