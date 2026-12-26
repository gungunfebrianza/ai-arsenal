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

function notifyAll() {
  currentNow = Date.now();
  listeners.forEach((cb) => cb());
}

function startTimerIfVisible() {
  if (timerId !== null || !isClockActive() || listeners.size === 0) return;
  currentNow = Date.now();
  timerId = window.setInterval(notifyAll, 1000);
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
    notifyAll();
    startTimerIfVisible();
  }
}

if (typeof document !== "undefined") {
  document.addEventListener("visibilitychange", () => {
    if (!isClockActive()) {
      stopTimer();
    } else if (listeners.size > 0) {
      notifyAll();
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
  return Math.floor(currentNow / 60_000) * 60_000;
}

export function useWallClockMs(): number {
  return useSyncExternalStore(subscribe, getSnapshot);
}

/**
 * Coarse 60-second wall-clock hook for layout/timeline/projection consumers so
 * cards, sparklines, and timelines avoid unnecessary 1-second re-renders.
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
    // Compact mode (Bento HUD, Advisor, Horizon) only displays d/h/m — quantizing to
    // 60s cuts React renders by 60x while Detailed mode keeps live second ticks.
    const useCoarse = compact || Boolean(expired) || !isoTime;
    const nowMs = useSyncExternalStore(
      subscribe,
      useCoarse ? getMinuteSnapshot : getSnapshot,
    );
    if (expired) {
      return <span>{compact ? "Reset" : "Reset passed · awaiting next prompt"}</span>;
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
  const nowMs = useSyncExternalStore(subscribe, getSnapshot);
  return (
    <>
      {prefix}
      {formatRelativeTime(isoTime, nowMs)}
    </>
  );
});
