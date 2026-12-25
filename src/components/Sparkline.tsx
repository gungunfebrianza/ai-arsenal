import React, { useId } from "react";

interface SparklineProps {
  points: number[];
  color: string;
  width?: number;
  height?: number;
}

export const Sparkline: React.FC<SparklineProps> = React.memo(
  ({ points, color, width = 116, height = 28 }) => {
    const uid = useId().replace(/:/g, "");
    const safePoints =
      points.length >= 2
        ? points
        : points.length === 1
          ? [points[0], points[0]]
          : [1, 1];

    const padX = 2;
    const padY = 4;
    const innerW = width - padX * 2;
    const innerH = height - padY * 2;

    const coords = safePoints.map((val, idx) => {
      const x = padX + (idx / (safePoints.length - 1)) * innerW;
      const clamped = Math.max(0, Math.min(1, val));
      const y = padY + (1 - clamped) * innerH;
      return { x, y };
    });

    const linePath = coords
      .map(
        (pt, i) => `${i === 0 ? "M" : "L"}${pt.x.toFixed(1)},${pt.y.toFixed(1)}`,
      )
      .join(" ");

    const areaPath = `${linePath} L${coords[coords.length - 1].x.toFixed(1)},${height} L${coords[0].x.toFixed(1)},${height} Z`;
    const gradId = `spark-${uid}`;
    const last = coords[coords.length - 1];

    return (
      <svg
        width={width}
        height={height}
        viewBox={`0 0 ${width} ${height}`}
        className="sparkline-svg"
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
        <circle
          cx={last.x}
          cy={last.y}
          r="2.4"
          fill={color}
          stroke="var(--bg-elevated)"
          strokeWidth="1"
        />
      </svg>
    );
  },
);
