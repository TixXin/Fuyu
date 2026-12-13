import type { ReactNode } from "react";
import { GAUGE_LEVELS, type MemoryLevel } from "./appUsage";

const SIZE = 196;
const CENTER = SIZE / 2;
const ARC_R = 80;
const TICK_R = 93;
const ARC_C = 2 * Math.PI * ARC_R;
const TICK_C = 2 * Math.PI * TICK_R;
const SWEEP = 0.75;
const ARC_L = ARC_C * SWEEP;
const ZONE_GAP = 4;
const ZONES: MemoryLevel[] = ["normal", "high", "veryHigh"];

function round(value: number) {
  return Math.round(value * 10) / 10;
}

export function MemoryReactor({ fill, level, live, children }: { fill: number; level: MemoryLevel | null; live: boolean; children: ReactNode }) {
  const zone = ARC_L / GAUGE_LEVELS;
  return (
    <div className={`mem-reactor${live ? " mem-reactor--live" : ""}${level ? ` mem-reactor--${level}` : ""}`} data-gauge={round(fill * 100)}>
      <span className="mem-reactor__glow" aria-hidden="true" />
      <svg className="mem-reactor__svg" viewBox={`0 0 ${SIZE} ${SIZE}`} aria-hidden="true">
        <g className="mem-reactor__spin">
          <circle className="mem-reactor__ticks" cx={CENTER} cy={CENTER} r={TICK_R} style={{ strokeDasharray: `1.2 ${round(TICK_C / 72 - 1.2)}` }} />
          <circle className="mem-reactor__comet" cx={CENTER} cy={CENTER} r={TICK_R} style={{ strokeDasharray: `${round(TICK_C * 0.16)} ${round(TICK_C)}` }} />
        </g>
        <g transform={`rotate(135 ${CENTER} ${CENTER})`}>
          {ZONES.map((name, index) => (
            <circle
              key={name}
              className={`mem-reactor__zone mem-reactor__zone--${name}`}
              cx={CENTER}
              cy={CENTER}
              r={ARC_R}
              style={{ strokeDasharray: `${round(zone - ZONE_GAP)} ${round(ARC_C)}`, strokeDashoffset: round(-(zone * index + ZONE_GAP / 2)) }}
            />
          ))}
          <circle className="mem-reactor__arc" cx={CENTER} cy={CENTER} r={ARC_R} style={{ strokeDasharray: `${round(Math.max(fill, 0.004) * ARC_L)} ${round(ARC_C)}` }} data-arc="gauge" />
        </g>
      </svg>
      <div className="mem-reactor__core">{children}</div>
    </div>
  );
}
