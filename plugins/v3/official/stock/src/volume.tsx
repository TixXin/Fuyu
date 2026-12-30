import type { AxisTick } from "./market.ts";
import type { TrendSeries, VolumeMove } from "./model.ts";

const WIDTH = 320;
const HEIGHT = 24;
const FILL = 0.7;

function toneOf(move: VolumeMove): string {
  return move > 0 ? "is-up" : move < 0 ? "is-down" : "is-flat";
}

export interface VolumeHover {
  bar: number;
  label: string;
  tipClass: string;
  left: string;
}

export function VolumeBars({
  series,
  ticks,
  hover,
}: {
  series: TrendSeries;
  ticks: readonly AxisTick[];
  hover: VolumeHover | null;
}) {
  const { volumes, moves, span } = series;
  const peak = Math.max(...volumes);
  const slot = WIDTH / volumes.length;
  return (
    <div className="fuyu-stock__volume">
      <svg className="fuyu-stock__svg" viewBox={`0 0 ${WIDTH} ${HEIGHT}`} preserveAspectRatio="none" aria-hidden="true">
        <GridLines ticks={ticks} span={span} width={WIDTH} height={HEIGHT} />
        {volumes.map((volume, index) => {
          if (volume <= 0) return null;
          const height = Math.max(1, (volume / peak) * HEIGHT);
          const tone = toneOf(moves[index]);
          const dim = hover !== null && hover.bar !== index;
          return (
            <rect
              key={index}
              className={dim ? `fuyu-stock__bar ${tone} is-dim` : `fuyu-stock__bar ${tone}`}
              x={(index + (1 - FILL) / 2) * slot}
              y={HEIGHT - height}
              width={slot * FILL}
              height={height}
            />
          );
        })}
      </svg>
      {hover && (
        <span className={hover.tipClass} style={{ left: hover.left }}>
          {hover.label}
        </span>
      )}
    </div>
  );
}

export function GridLines({ ticks, span, width, height }: { ticks: readonly AxisTick[]; span: number; width: number; height: number }) {
  return (
    <>
      {ticks.slice(1, -1).map(({ at }) => (
        <line
          key={at}
          className="fuyu-stock__gridline"
          x1={(at / span) * width}
          x2={(at / span) * width}
          y1="0"
          y2={height}
          vectorEffect="non-scaling-stroke"
        />
      ))}
    </>
  );
}

export function TimeAxis({ ticks, span }: { ticks: readonly AxisTick[]; span: number }) {
  return (
    <div className="fuyu-stock__axis" aria-hidden="true">
      {ticks.map(({ at, label }) => (
        <span key={at} className={at === 0 ? "is-first" : at >= span ? "is-last" : undefined} style={{ left: `${(at / span) * 100}%` }}>
          {label}
        </span>
      ))}
    </div>
  );
}
