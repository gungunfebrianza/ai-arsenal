import React, { useCallback, useEffect, useRef, useState } from "react";
import type { ManualDisplayMode, ManualUnit } from "../types";
import {
  currencySymbol,
  formatUnitDelta,
  formatUnitValue,
  getHealthColor,
} from "../utils/format";

interface ArsenalSlidebarProps {
  value: number;
  min?: number;
  max: number;
  unit: ManualUnit;
  /** ISO currency for `usd`-type balances; empty means USD */
  currency?: string | null;
  displayMode?: ManualDisplayMode;
  accentColor?: string;
  step?: number;
  compact?: boolean;
  hideSteppers?: boolean;
  disableHealthColors?: boolean;
  disabled?: boolean;
  /** Optional low-balance alert threshold % (e.g. 20); null disables health pulsing */
  alertThresholdPct?: number | null;
  /** Increment to trigger a brief visual shimmer pulse (e.g. after Refill/Reset) */
  pulseKey?: number;
  /** Optional item ID to pair with stable onChangeById/onCommitById callbacks */
  itemId?: string;
  onChange?: (nextValue: number) => void;
  onCommit?: (finalValue: number) => void;
  onChangeById?: (id: string, nextValue: number) => void;
  onCommitById?: (id: string, finalValue: number) => void;
}

const SEGMENTS = 24;
const SEGMENT_INDICES = Array.from({ length: SEGMENTS }, (_, i) => i);
const MILESTONES = [0, 0.25, 0.5, 0.75, 1];

export const ArsenalSlidebar: React.FC<ArsenalSlidebarProps> = React.memo(
  ({
    value,
    min = 0,
    max,
    unit,
    currency = null,
    displayMode = "remaining",
    accentColor,
    step,
    compact = false,
    hideSteppers = false,
    disableHealthColors = false,
    disabled = false,
    alertThresholdPct = 20,
    pulseKey = 0,
    itemId,
    onChange,
    onCommit,
    onChangeById,
    onCommitById,
  }) => {
    const safeMax = Math.max(1, max);
    const safeMin = Math.max(0, Math.min(min, safeMax - 0.0001));
    const span = Math.max(0.0001, safeMax - safeMin);
    const clamped = Math.max(safeMin, Math.min(safeMax, value));
    // Track ratio maps [safeMin, safeMax] -> [0, 1] cleanly so min > 0 has no dead zone
    const trackRatio = Math.max(0, Math.min(1, (clamped - safeMin) / span));
    // Capacity ratio maps [0, safeMax] -> [0, 1] for balance percentage & health state
    const capacityRatio = Math.max(0, Math.min(1, clamped / safeMax));

    // Health ratio: in "remaining" mode high = healthy; in "used" mode high = warning
    const healthRatio =
      displayMode === "remaining" ? capacityRatio : 1 - capacityRatio;
    const healthPct = healthRatio * 100;
    const hasAlertThreshold =
      !disableHealthColors &&
      alertThresholdPct !== null &&
      alertThresholdPct !== undefined &&
      alertThresholdPct > 0;
    const critPct = hasAlertThreshold ? alertThresholdPct! : 0;
    const warnPct = hasAlertThreshold ? Math.min(95, critPct + 12) : 0;

    const isLowHealth = hasAlertThreshold && healthPct <= critPct;
    const isWarnHealth =
      hasAlertThreshold && healthPct > critPct && healthPct <= warnPct;
    const baseAccent =
      accentColor ?? getHealthColor(healthRatio, warnPct || 50, critPct || 20);
    const activeColor = isLowHealth ? "var(--red)" : baseAccent;

    const trackRef = useRef<HTMLDivElement>(null);
    const [dragging, setDragging] = useState(false);
    const [dragStartVal, setDragStartVal] = useState<number>(clamped);
    const [editingNumber, setEditingNumber] = useState(false);
    const [draftNumber, setDraftNumber] = useState(String(clamped));
    const [loggingSpend, setLoggingSpend] = useState(false);
    const [spendDraft, setSpendDraft] = useState("");
    const [shimmering, setShimmering] = useState(false);

    const latestValRef = useRef(clamped);
    latestValRef.current = clamped;

    const emitChange = useCallback(
      (next: number) => {
        if (itemId && onChangeById) {
          onChangeById(itemId, next);
        } else {
          onChange?.(next);
        }
      },
      [itemId, onChange, onChangeById],
    );

    const emitCommit = useCallback(
      (finalVal: number) => {
        if (itemId && onCommitById) {
          onCommitById(itemId, finalVal);
        } else {
          onCommit?.(finalVal);
        }
      },
      [itemId, onCommit, onCommitById],
    );

    const emitChangeRef = useRef(emitChange);
    emitChangeRef.current = emitChange;
    const emitCommitRef = useRef(emitCommit);
    emitCommitRef.current = emitCommit;

    const commitTimerRef = useRef<number | null>(null);
    const pendingCommitRef = useRef<number | null>(null);

    const flushPendingCommit = useCallback(() => {
      if (commitTimerRef.current !== null) {
        window.clearTimeout(commitTimerRef.current);
        commitTimerRef.current = null;
      }
      if (pendingCommitRef.current !== null) {
        const val = pendingCommitRef.current;
        pendingCommitRef.current = null;
        emitCommitRef.current(val);
      }
    }, []);

    const cancelPendingCommit = useCallback(() => {
      if (commitTimerRef.current !== null) {
        window.clearTimeout(commitTimerRef.current);
        commitTimerRef.current = null;
      }
      pendingCommitRef.current = null;
    }, []);

    const scheduleDebouncedCommit = useCallback((val: number) => {
      pendingCommitRef.current = val;
      if (commitTimerRef.current !== null) {
        window.clearTimeout(commitTimerRef.current);
      }
      commitTimerRef.current = window.setTimeout(() => {
        commitTimerRef.current = null;
        const pending = pendingCommitRef.current;
        pendingCommitRef.current = null;
        if (pending !== null) {
          emitCommitRef.current(pending);
        }
      }, 180);
    }, []);

    useEffect(() => {
      return () => flushPendingCommit();
    }, [flushPendingCommit]);

    useEffect(() => {
      if (pulseKey <= 0) return;
      setShimmering(true);
      const t = window.setTimeout(() => setShimmering(false), 520);
      return () => window.clearTimeout(t);
    }, [pulseKey]);

    const computedStep =
      step ??
      (unit === "usd"
        ? safeMax <= 25
          ? 0.25
          : 1
        : unit === "percent"
          ? 1
          : safeMax <= 100
            ? 1
            : Math.max(1, Math.round(safeMax / 100)));

    const roundToStep = useCallback(
      (raw: number) => {
        const snapped = Math.round(raw / computedStep) * computedStep;
        const precision = unit === "usd" ? 100 : 1;
        const rounded = Math.round(snapped * precision) / precision;
        return Math.max(safeMin, Math.min(safeMax, rounded));
      },
      [computedStep, safeMax, safeMin, unit],
    );

    // Non-passive native wheel listener: only adjusts when focused OR Shift/Alt is held,
    // so normal page scrolling never hijacks or mutates credit balances.
    useEffect(() => {
      const el = trackRef.current;
      if (!el) return;

      const onNativeWheel = (e: WheelEvent) => {
        if (disabled) return;
        const isFocused = document.activeElement === el;
        if (!isFocused && !e.shiftKey && !e.altKey) {
          return;
        }
        e.preventDefault();
        const dir = e.deltaY < 0 ? 1 : -1;
        const mult = e.shiftKey ? 5 : 1;
        const next = roundToStep(
          latestValRef.current + dir * computedStep * mult,
        );
        if (next !== latestValRef.current) {
          latestValRef.current = next;
          emitChangeRef.current(next);
          scheduleDebouncedCommit(next);
        }
      };

      el.addEventListener("wheel", onNativeWheel, { passive: false });
      return () => el.removeEventListener("wheel", onNativeWheel);
    }, [computedStep, disabled, roundToStep, scheduleDebouncedCommit]);

    const valueFromClientX = useCallback(
      (clientX: number, shiftKey: boolean) => {
        const el = trackRef.current;
        if (!el) return latestValRef.current;
        const rect = el.getBoundingClientRect();
        const rawRatio = Math.max(
          0,
          Math.min(1, (clientX - rect.left) / Math.max(1, rect.width)),
        );

        let targetRatio = rawRatio;
        if (!shiftKey) {
          for (const m of MILESTONES) {
            if (Math.abs(rawRatio - m) < 0.018) {
              targetRatio = m;
              break;
            }
          }
        }

        return roundToStep(safeMin + targetRatio * span);
      },
      [roundToStep, safeMin, span],
    );

    const handlePointerDown = (e: React.PointerEvent<HTMLDivElement>) => {
      if (disabled || e.button !== 0) return;
      cancelPendingCommit();
      e.currentTarget.focus();
      e.currentTarget.setPointerCapture(e.pointerId);
      setDragging(true);
      setDragStartVal(latestValRef.current);
      const next = valueFromClientX(e.clientX, e.shiftKey);
      latestValRef.current = next;
      emitChange(next);
    };

    const handlePointerMove = (e: React.PointerEvent<HTMLDivElement>) => {
      if (!dragging) return;
      const next = valueFromClientX(e.clientX, e.shiftKey);
      if (next !== latestValRef.current) {
        latestValRef.current = next;
        emitChange(next);
      }
    };

    const handlePointerUp = (e: React.PointerEvent<HTMLDivElement>) => {
      if (!dragging) return;
      try {
        e.currentTarget.releasePointerCapture(e.pointerId);
      } catch {
        // ignore
      }
      setDragging(false);
      emitCommit(latestValRef.current);
    };

    const handleKeyDown = (e: React.KeyboardEvent<HTMLDivElement>) => {
      if (disabled) return;
      let delta = 0;
      const big = e.shiftKey ? 5 : 1;
      if (e.key === "ArrowRight" || e.key === "ArrowUp")
        delta = computedStep * big;
      if (e.key === "ArrowLeft" || e.key === "ArrowDown")
        delta = -computedStep * big;
      if (e.key === "Home") {
        cancelPendingCommit();
        emitChange(safeMin);
        emitCommit(safeMin);
        e.preventDefault();
        return;
      }
      if (e.key === "End") {
        cancelPendingCommit();
        emitChange(safeMax);
        emitCommit(safeMax);
        e.preventDefault();
        return;
      }
      if (delta !== 0) {
        e.preventDefault();
        const next = roundToStep(latestValRef.current + delta);
        latestValRef.current = next;
        emitChange(next);
        scheduleDebouncedCommit(next);
      }
    };

    const nudgeValue = (rawDelta: number) => {
      cancelPendingCommit();
      // Preserve exact chip deltas (e.g. -25 cr, -$0.50) without snapping to coarse slider step
      const precision = unit === "usd" ? 100 : 1;
      const next =
        Math.round(
          Math.max(safeMin, Math.min(safeMax, latestValRef.current + rawDelta)) *
            precision,
        ) / precision;
      latestValRef.current = next;
      emitChange(next);
      emitCommit(next);
    };

    const smartChips = (() => {
      if (unit === "usd") {
        const big = safeMax >= 100 ? 10 : safeMax >= 25 ? 5 : 2;
        const small = safeMax >= 25 ? 1 : 0.5;
        const symbol = currencySymbol(currency);
        return {
          bigDelta: big,
          smallDelta: small,
          negBig: `-${symbol}${big}`,
          negSmall: `-${symbol}${small}`,
          posSmall: `+${symbol}${small}`,
          posBig: `+${symbol}${big}`,
        };
      }
      if (unit === "credits") {
        const big = safeMax >= 500 ? 100 : safeMax >= 100 ? 25 : 10;
        const small = safeMax >= 500 ? 25 : safeMax >= 100 ? 5 : 2;
        return {
          bigDelta: big,
          smallDelta: small,
          negBig: `-${big}`,
          negSmall: `-${small}`,
          posSmall: `+${small}`,
          posBig: `+${big}`,
        };
      }
      if (unit === "requests") {
        const big = safeMax >= 200 ? 50 : 10;
        const small = safeMax >= 200 ? 10 : 2;
        return {
          bigDelta: big,
          smallDelta: small,
          negBig: `-${big}`,
          negSmall: `-${small}`,
          posSmall: `+${small}`,
          posBig: `+${big}`,
        };
      }
      return {
        bigDelta: safeMax * 0.1,
        smallDelta: safeMax * 0.02,
        negBig: "-10%",
        negSmall: "-",
        posSmall: "+",
        posBig: "+10%",
      };
    })();

    const commitLogSpend = () => {
      cancelPendingCommit();
      const parsed = parseFloat(spendDraft);
      if (!Number.isNaN(parsed) && parsed > 0) {
        const delta = displayMode === "remaining" ? -parsed : parsed;
        const precision = unit === "usd" ? 100 : 1;
        const next =
          Math.round(
            Math.max(safeMin, Math.min(safeMax, latestValRef.current + delta)) *
              precision,
          ) / precision;
        latestValRef.current = next;
        emitChange(next);
        emitCommit(next);
      }
      setSpendDraft("");
      setLoggingSpend(false);
    };

    useEffect(() => {
      if (!editingNumber) {
        setDraftNumber(
          unit === "usd" ? clamped.toFixed(2) : String(Math.round(clamped)),
        );
      }
    }, [clamped, editingNumber, unit]);

    const commitManualInput = () => {
      cancelPendingCommit();
      const parsed = parseFloat(draftNumber);
      if (!Number.isNaN(parsed)) {
        const next = Math.max(safeMin, Math.min(safeMax, parsed));
        emitChange(next);
        emitCommit(next);
      }
      setEditingNumber(false);
    };

    const activeCells = Math.round(trackRatio * SEGMENTS);
    const dragDelta = clamped - dragStartVal;
    const pctDisplay = Math.round(capacityRatio * 100);

    // Clamp floating pill anchor near 0% and 100% so it never clips outside the card
    const pillTranslateX =
      trackRatio < 0.16 ? "-12%" : trackRatio > 0.84 ? "-88%" : "-50%";

    return (
      <div
        className={`arsenal-slidebar ${compact ? "is-compact" : ""} ${disabled ? "is-disabled" : ""} ${dragging ? "is-dragging" : ""} ${isLowHealth ? "is-critical" : isWarnHealth ? "is-warn" : ""} ${shimmering ? "is-shimmering" : ""}`}
        style={
          {
            "--sb-accent": activeColor,
            "--sb-brand": baseAccent,
          } as React.CSSProperties
        }
      >
        <div
          ref={trackRef}
          role="slider"
          tabIndex={disabled ? -1 : 0}
          aria-disabled={disabled}
          aria-valuemin={safeMin}
          aria-valuemax={safeMax}
          aria-valuenow={clamped}
          className="sb-rail-wrap"
          onPointerDown={handlePointerDown}
          onPointerMove={handlePointerMove}
          onPointerUp={handlePointerUp}
          onPointerCancel={handlePointerUp}
          onKeyDown={handleKeyDown}
          onBlur={flushPendingCommit}
          title="Drag, click + scroll wheel, or use arrow keys (hold Shift for fine precision)"
        >
          <div
            className="sb-energy-glow"
            style={{ width: `${Math.max(2, trackRatio * 100)}%` }}
          />

          <div className="sb-cells">
            {SEGMENT_INDICES.map((i) => {
              const lit = i < activeCells;
              const isEdge = i === activeCells - 1;
              const cellRatio = (i + 1) / SEGMENTS;
              return (
                <span
                  key={i}
                  className={`sb-cell ${lit ? "is-lit" : ""} ${isEdge ? "is-edge" : ""}`}
                  style={
                    lit ? { opacity: 0.45 + 0.55 * cellRatio } : undefined
                  }
                />
              );
            })}
          </div>

          <div className="sb-milestones" aria-hidden="true">
            {MILESTONES.map((m) => (
              <span
                key={m}
                className={`sb-tick ${Math.abs(trackRatio - m) < 0.025 ? "is-snapped" : ""}`}
                style={{ left: `${m * 100}%` }}
              />
            ))}
          </div>

          <div className="sb-thumb" style={{ left: `${trackRatio * 100}%` }}>
            <span className="sb-thumb-core" />
            {dragging && (
              <div
                className="sb-float-pill"
                style={{ transform: `translateX(${pillTranslateX})` }}
              >
                <span className="sb-float-val">
                  {formatUnitValue(clamped, unit, currency)}
                </span>
                {Math.abs(dragDelta) >= 0.01 && (
                  <span className="sb-float-delta">
                    {formatUnitDelta(dragDelta, unit, currency)}
                  </span>
                )}
              </div>
            )}
          </div>
        </div>

        {/* Etched milestone scale revealed smoothly on hover/drag */}
        {!compact && (
          <div className="sb-scale-row" aria-hidden="true">
            <span>{safeMin > 0 ? `${Math.round(safeMin)}%` : "0%"}</span>
            <span>25%</span>
            <span>50%</span>
            <span>75%</span>
            <span>{safeMax !== 100 && unit === "percent" ? `${Math.round(safeMax)}%` : "100%"}</span>
          </div>
        )}

        {!hideSteppers && (
          <div className="sb-footer">
            <div className="sb-quick-group">
              <button
                type="button"
                className="sb-chip"
                onClick={() => nudgeValue(-smartChips.bigDelta)}
                title={`Subtract ${smartChips.bigDelta}`}
              >
                {smartChips.negBig}
              </button>
              <button
                type="button"
                className="sb-chip"
                onClick={() => nudgeValue(-smartChips.smallDelta)}
                title={`Subtract ${smartChips.smallDelta}`}
              >
                {smartChips.negSmall}
              </button>
            </div>

            <div className="sb-readout">
              {loggingSpend ? (
                <div className="sb-spend-wrap">
                  <span className="sb-spend-sign">
                    {displayMode === "remaining" ? "−" : "+"}
                  </span>
                  <input
                    type="number"
                    className="sb-inline-input is-spend"
                    placeholder={unit === "usd" ? "1.50" : "50"}
                    value={spendDraft}
                    step={computedStep}
                    min={0}
                    autoFocus
                    onChange={(e) => setSpendDraft(e.target.value)}
                    onBlur={commitLogSpend}
                    onKeyDown={(e) => {
                      if (e.key === "Enter") commitLogSpend();
                      if (e.key === "Escape") {
                        setSpendDraft("");
                        setLoggingSpend(false);
                      }
                    }}
                  />
                </div>
              ) : editingNumber ? (
                <input
                  type="number"
                  className="sb-inline-input"
                  value={draftNumber}
                  step={computedStep}
                  min={safeMin}
                  max={safeMax}
                  autoFocus
                  onChange={(e) => setDraftNumber(e.target.value)}
                  onBlur={commitManualInput}
                  onKeyDown={(e) => {
                    if (e.key === "Enter") commitManualInput();
                    if (e.key === "Escape") {
                      e.stopPropagation();
                      setEditingNumber(false);
                    }
                  }}
                />
              ) : (
                <button
                  type="button"
                  className="sb-value-btn"
                  onClick={() => setEditingNumber(true)}
                  title="Click to type exact balance"
                >
                  <span className="sb-value-main">
                    {formatUnitValue(clamped, unit, currency)}
                  </span>
                  {unit !== "percent" && (
                    <span className="sb-value-max">
                      / {formatUnitValue(safeMax, unit, currency)}
                    </span>
                  )}
                  <span
                    className={`sb-value-pct ${isLowHealth ? "is-low" : isWarnHealth ? "is-warn" : ""}`}
                  >
                    {pctDisplay}% {displayMode === "remaining" ? "left" : "used"}
                  </span>
                </button>
              )}
            </div>

            <div className="sb-quick-group">
              <button
                type="button"
                className="sb-chip is-spend-btn"
                onClick={() => setLoggingSpend((v) => !v)}
                title={
                  displayMode === "remaining"
                    ? "Log a specific spend / deduction"
                    : "Log additional usage"
                }
              >
                {displayMode === "remaining" ? "-" : "+"}
                {unit === "usd"
                  ? currencySymbol(currency).trim()
                  : unit === "credits"
                    ? "cr"
                    : unit === "requests"
                      ? "req"
                      : "%"}
              </button>
              <button
                type="button"
                className="sb-chip"
                onClick={() => nudgeValue(smartChips.smallDelta)}
                title={`Add ${smartChips.smallDelta}`}
              >
                {smartChips.posSmall}
              </button>
            </div>
          </div>
        )}
      </div>
    );
  },
);
