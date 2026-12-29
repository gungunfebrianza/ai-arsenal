import React, { useId, useState } from "react";
import { formatDateTime, sparklineOffsets } from "../utils/format";

interface SparklineProps {
  points: number[];
  /** Epoch ms of each point; positions them by time instead of evenly */
  times?: number[];
  color: string;
  width?: number;
  height?: number;
  /** Optional burn rate in %/hr to render a dashed forward trajectory line */
  burnRatePctPerHr?: number;
  /** Optional hours remaining until quota reset for depletion comparison */
  hoursUntilReset?: number | null;
}

/** Clock time, with the date once the chart covers more than a day. */
function formatPointTime(ts: number, firstTs: number): string {
  const spansDays = Date.now() - firstTs > 86_400_000;
  return formatDateTime(ts, {
    ...(spansDays ? { month: "short", day: "numeric" } : {}),
    hour: "2-digit",
    minute: "2-digit",
  });
}

export const Sparkline: React.FC<SparklineProps> = React.memo(
  ({
    points,
    times,
    color,
    width = 116,
    height = 28,
    burnRatePctPerHr = 0,
    hoursUntilReset = null,
  }) => {
    const uid = useId().replace(/:/g, "");
    const [scrubIdx, setScrubIdx] = useState<number | null>(null);
    const safePoints =
      points.length >= 2
        ? points
        : points.length === 1
          ? [points[0], points[0]]
          : [1, 1];

    const hasProjection = burnRatePctPerHr > 0.15;
    const padX = 2;
    const padY = 4;
    const fullW = width - padX * 2;
    const historyW = hasProjection ? fullW * 0.74 : fullW;
    const innerH = height - padY * 2;

    const latestFrac = Math.max(
      0,
      Math.min(1, safePoints[safePoints.length - 1]),
    );

    // Project forward to reset window (capped at 8h horizon) or depletion
    let projectedFrac = latestFrac;
    let depletesBeforeReset = false;
    if (hasProjection) {
      const horizonHrs =
        hoursUntilReset !== null && hoursUntilReset > 0
          ? Math.min(hoursUntilReset, 8)
          : 3;
      const dropFrac = (burnRatePctPerHr / 100) * horizonHrs;
      projectedFrac = Math.max(0, latestFrac - dropFrac);

      if (hoursUntilReset !== null && hoursUntilReset > 0) {
        const hoursToZero = (latestFrac * 100) / burnRatePctPerHr;
        depletesBeforeReset = hoursToZero < hoursUntilReset;
      }
    }

    // Dynamic Y scaling: gently zoom in when history is narrow so real slopes are legible
    const allVals = hasProjection
      ? [...safePoints, projectedFrac]
      : safePoints;
    const minVal = allVals.reduce((m, v) => Math.min(m, v), 1);
    const maxVal = allVals.reduce((m, v) => Math.max(m, v), 0);
    const span = maxVal - minVal;
    const yMin = span < 0.35 ? Math.max(0, minVal - 0.14) : 0;
    const yMax = span < 0.35 ? Math.min(1, maxVal + 0.08) : 1;
    const yRange = Math.max(0.15, yMax - yMin);

    const mapY = (val: number) => {
      const clamped = Math.max(yMin, Math.min(yMax, val));
      return padY + (1 - (clamped - yMin) / yRange) * innerH;
    };

    const offsets = sparklineOffsets(safePoints.length, times);
    const timeLabels =
      times && times.length === safePoints.length
        ? times.map((ts) => formatPointTime(ts, times[0]))
        : null;
    const coords = safePoints.map((val, idx) => {
      const x = padX + offsets[idx] * historyW;
      return { x, y: mapY(val), pct: Math.round(Math.max(0, Math.min(1, val)) * 100) };
    });

    const linePath = coords
      .map(
        (pt, i) => `${i === 0 ? "M" : "L"}${pt.x.toFixed(1)},${pt.y.toFixed(1)}`,
      )
      .join(" ");

    const areaPath = `${linePath} L${coords[coords.length - 1].x.toFixed(1)},${height} L${coords[0].x.toFixed(1)},${height} Z`;
    const gradId = `spark-${uid}`;
    const last = coords[coords.length - 1];
    const projX = padX + fullW;
    const projY = mapY(projectedFrac);
    const projColor = depletesBeforeReset ? "#ef4444" : color;

    const handleMouseMove = (e: React.MouseEvent<SVGSVGElement>) => {
      const rect = e.currentTarget.getBoundingClientRect();
      // The chart may be stretched to its container, so convert to its own units
      const relX = ((e.clientX - rect.left) * width) / Math.max(1, rect.width);
      if (hasProjection && relX > padX + historyW + 4) {
        setScrubIdx(-1); // Inspect projected point
        return;
      }
      const ratio = Math.max(0, Math.min(1, (relX - padX) / Math.max(1, historyW)));
      setScrubIdx(
        offsets.reduce(
          (best, offset, idx) =>
            Math.abs(offset - ratio) < Math.abs(offsets[best] - ratio)
              ? idx
              : best,
          0,
        ),
      );
    };

    const inspected =
      scrubIdx === null || scrubIdx >= coords.length
        ? null
        : scrubIdx === -1
          ? {
              x: projX,
              y: projY,
              label: `~${Math.round(projectedFrac * 100)}%`,
              color: projColor,
            }
          : {
              x: coords[scrubIdx].x,
              y: coords[scrubIdx].y,
              label: timeLabels
                ? `${coords[scrubIdx].pct}% · ${timeLabels[scrubIdx]}`
                : `${coords[scrubIdx].pct}%`,
              color,
            };

    return (
      <div className="sparkline-interactive">
        <svg
          width={width}
          height={height}
          viewBox={`0 0 ${width} ${height}`}
          className="sparkline-svg"
          onMouseMove={handleMouseMove}
          onMouseLeave={() => setScrubIdx(null)}
          aria-hidden="true"
        >
          <defs>
            <linearGradient id={gradId} x1="0" y1="0" x2="0" y2="1">
              <stop offset="0%" stopColor={color} stopOpacity="0.34" />
              <stop offset="100%" stopColor={color} stopOpacity="0.0" />
            </linearGradient>
          </defs>
          <path d={areaPath} fill={`url(#${gradId})`} />
          <path
            d={linePath}
            fill="none"
            stroke={color}
            strokeWidth="1.75"
            strokeLinecap="round"
            strokeLinejoin="round"
          />
          {hasProjection && (
            <>
              <line
                x1={last.x.toFixed(1)}
                y1={last.y.toFixed(1)}
                x2={projX.toFixed(1)}
                y2={projY.toFixed(1)}
                stroke={projColor}
                strokeWidth="1.35"
                strokeDasharray="2.5 2.5"
                strokeOpacity="0.82"
                strokeLinecap="round"
              />
              <circle
                cx={projX}
                cy={projY}
                r="1.7"
                fill={projColor}
                opacity="0.85"
              />
            </>
          )}
          {inspected ? (
            <>
              <line
                x1={inspected.x}
                y1={2}
                x2={inspected.x}
                y2={height - 1}
                stroke={inspected.color}
                strokeWidth="1"
                strokeOpacity="0.4"
              />
              <circle
                cx={inspected.x}
                cy={inspected.y}
                r="2.8"
                fill={inspected.color}
                stroke="var(--bg-elevated)"
                strokeWidth="1.2"
              />
            </>
          ) : (
            <circle
              cx={last.x}
              cy={last.y}
              r="2.4"
              fill={color}
              stroke="var(--bg-elevated)"
              strokeWidth="1"
            />
          )}
        </svg>
        {inspected && (
          <span
            className="sparkline-scrub-badge"
            style={{ color: inspected.color }}
          >
            {inspected.label}
          </span>
        )}
      </div>
    );
  },
);
