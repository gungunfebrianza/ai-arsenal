import React, { useSyncExternalStore } from "react";
import {
  formatCountdown,
  formatCountdownCompact,
  formatLocalResetClock,
  formatRelativeTime,
} from "../utils/format";

/**
 * Shared 1-second wall-clock store that pauses deterministically whenever the
 * flyout window is hidden in the tray / menu bar (`document.hidden` OR native
 * Tauri visibility events on macOS WKWebView), preventing background CPU wakeups
 * and isolating re-renders strictly to text leaf nodes.
 */
let currentNow = Date.now();
// Monotonic coarse timestamp updated at least every 60s (and immediately on window
// reveal), NEVER floored backwards into the past so relative/compact times never regress.
let minuteNow = currentNow;
let timerId: number | null = null;
// In Tauri desktop mode, start paused until initial visibility is confirmed so
// `--minimized` login launches produce zero background 1-second timer wakeups.
let nativeWindowVisible =
  typeof window !== "undefined" &&
  !("__TAURI_INTERNALS__" in (window as unknown as Record<string, unknown>));
const listeners = new Set<() => void>();

function isClockActive(): boolean {
  if (typeof document === "undefined") return false;
  return nativeWindowVisible && !document.hidden;
}

function notifyAll(forceMinuteSync = false) {
  currentNow = Date.now();
  if (forceMinuteSync || currentNow - minuteNow >= 60_000 || currentNow < minuteNow) {
    minuteNow = currentNow;
  }
  listeners.forEach((cb) => cb());
}

function startTimerIfVisible() {
  if (timerId !== null || !isClockActive() || listeners.size === 0) return;
  currentNow = Date.now();
  minuteNow = currentNow;
  timerId = window.setInterval(() => notifyAll(false), 1000);
}

function stopTimer() {
  if (timerId !== null) {
    window.clearInterval(timerId);
    timerId = null;
  }
}

export function setNativeWindowVisible(visible: boolean) {
  nativeWindowVisible = visible;
  if (!isClockActive()) {
    stopTimer();
  } else if (listeners.size > 0) {
    notifyAll(true);
    startTimerIfVisible();
  }
}

if (typeof document !== "undefined") {
  document.addEventListener("visibilitychange", () => {
    if (!isClockActive()) {
      stopTimer();
    } else if (listeners.size > 0) {
      notifyAll(true);
      startTimerIfVisible();
    }
  });
}

function subscribe(cb: () => void) {
  listeners.add(cb);
  startTimerIfVisible();
  return () => {
    listeners.delete(cb);
    if (listeners.size === 0) {
      stopTimer();
    }
  };
}

function getSnapshot() {
  return currentNow;
}

function getMinuteSnapshot() {
  return minuteNow;
}

/**
 * Adaptive snapshot: ticks every second only when an event needs second-level
 * precision, otherwise re-renders once per minute with a monotonic `minuteNow`.
 */
function useAdaptiveClockMs(needsSeconds: boolean): number {
  return useSyncExternalStore(
    subscribe,
    needsSeconds ? getSnapshot : getMinuteSnapshot,
  );
}

export function useWallClockMs(): number {
  return useSyncExternalStore(subscribe, getSnapshot);
}

/**
 * Coarse 60-second monotonic wall-clock hook for layout/timeline/projection consumers
 * so cards, sparklines, and timelines avoid unnecessary 1-second re-renders.
 */
export function useMinuteClockMs(): number {
  return useSyncExternalStore(subscribe, getMinuteSnapshot);
}

export const CountdownText: React.FC<{
  isoTime: string | null;
  expired?: boolean;
  compact?: boolean;
  fallback?: string;
}> = React.memo(
  ({ isoTime, expired, compact = false, fallback = "Full capacity — idle" }) => {
    const targetTs = isoTime ? Date.parse(isoTime) : Number.NaN;
    // Compact mode and multi-day countdowns don't display seconds -> use monotonic minute clock
    const remainingMs = Number.isNaN(targetTs) ? Infinity : targetTs - currentNow;
    const needsSeconds =
      !expired &&
      !compact &&
      !Number.isNaN(targetTs) &&
      remainingMs < 86_400_000 &&
      remainingMs > 0;
    const nowMs = useAdaptiveClockMs(needsSeconds);
    if (expired) {
      return (
        <span>
          {compact ? "Reset" : "Reset passed · awaiting next prompt"}
        </span>
      );
    }
    if (!isoTime) {
      return <span>{fallback}</span>;
    }
    return (
      <span title={formatLocalResetClock(isoTime)}>
        {compact
          ? formatCountdownCompact(isoTime, nowMs)
          : `Resets in ${formatCountdown(isoTime, nowMs)}`}
      </span>
    );
  },
);

export const RelativeTimeText: React.FC<{
  isoTime: string | null;
  prefix?: string;
}> = React.memo(({ isoTime, prefix = "" }) => {
  const ts = isoTime ? Date.parse(isoTime) : Number.NaN;
  const ageMs = Number.isNaN(ts) ? Infinity : currentNow - ts;
  // Tick per-second while < 60s old; once switched to minute clock, read Math.max(nowMs, currentNow)
  // only via monotonic minuteNow (which is synchronized when crossing 60s) so it never jumps back.
  const needsSeconds = !Number.isNaN(ts) && ageMs >= -5_000 && ageMs < 65_000;
  const nowMs = useAdaptiveClockMs(needsSeconds);
  const displayNow =
    !needsSeconds && ageMs >= 65_000 && nowMs < ts + 60_000
      ? ts + 60_000
      : nowMs;
  return (
    <>
      {prefix}
      {formatRelativeTime(isoTime, displayNow)}
    </>
  );
});
