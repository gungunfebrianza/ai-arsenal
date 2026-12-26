import React, { useSyncExternalStore } from "react";
import {
  formatCountdown,
  formatCountdownCompact,
  formatLocalResetClock,
  formatRelativeTime,
} from "../utils/format";

/**
 * Shared 1-second wall-clock store that automatically pauses whenever the
 * flyout window is hidden in the tray (`document.hidden`), preventing wasted
 * background WebView2 CPU and isolating re-renders strictly to text leaf nodes.
 */
let currentNow = Date.now();
let timerId: number | null = null;
const listeners = new Set<() => void>();

function notifyAll() {
  currentNow = Date.now();
  listeners.forEach((cb) => cb());
}

function startTimerIfVisible() {
  if (timerId !== null || document.hidden || listeners.size === 0) return;
  currentNow = Date.now();
  timerId = window.setInterval(notifyAll, 1000);
}

function stopTimer() {
  if (timerId !== null) {
    window.clearInterval(timerId);
    timerId = null;
  }
}

if (typeof document !== "undefined") {
  document.addEventListener("visibilitychange", () => {
    if (document.hidden) {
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

export function useWallClockMs(): number {
  return useSyncExternalStore(subscribe, getSnapshot);
}

export const CountdownText: React.FC<{
  isoTime: string | null;
  expired?: boolean;
  compact?: boolean;
  fallback?: string;
}> = React.memo(
  ({ isoTime, expired, compact = false, fallback = "Full capacity — idle" }) => {
    const nowMs = useSyncExternalStore(subscribe, getSnapshot);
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
