import { useTranslation } from "../../i18n";
import type { MemoryTrend } from "./appUsage";
import { megabytes } from "./pluginDisplay";
import { sparkGeometry } from "./memorySpark";
import { HISTORY_POINTS } from "./useAppUsage";

const WIDTH = 320;
const HEIGHT = 92;

export function MemorySparkline({ history, samples, trend, live, normalBytes }: { history: readonly number[]; samples: number; trend: MemoryTrend; live: boolean; normalBytes: number }) {
  const text = useTranslation().settings.pluginHost.page.diagnostics.self;
  const geometry = sparkGeometry(history, WIDTH, HEIGHT, HISTORY_POINTS, normalBytes);
  const now = history.length > 0 ? megabytes(history[history.length - 1]) : text.measuring;
  const normalTop = `${(geometry.yOf(normalBytes) / HEIGHT) * 100}%`;
  return (
    <figure className="mem-spark" data-memory-trend={trend} data-history={history.length}>
      <figcaption className="mem-spark__head">
        <span className="mem-spark__title">{text.history}</span>
        <span className={`mem-spark__trend mem-spark__trend--${trend}`}>{text.trend[trend]}</span>
        {history.length > 1 ? <span className="mem-spark__range">{text.range(megabytes(geometry.min), megabytes(geometry.max))}</span> : null}
      </figcaption>
      <div className="mem-spark__plot" role="img" aria-label={text.chartLabel(now, text.trend[trend])}>
        <span className="mem-spark__grid" aria-hidden="true" />
        <span className="mem-spark__normal" style={{ top: normalTop }} aria-hidden="true">
          <em>{text.normalLine}</em>
        </span>
        {live && samples > 0 ? <span key={samples} className="mem-spark__sweep" aria-hidden="true" /> : null}
        <svg className="mem-spark__svg" viewBox={`0 0 ${WIDTH} ${HEIGHT}`} preserveAspectRatio="none" aria-hidden="true">
          <defs>
            <linearGradient id="mem-spark-fill" x1="0" y1="0" x2="0" y2="1">
              <stop className="mem-spark__stop-top" offset="0" />
              <stop className="mem-spark__stop-bottom" offset="1" />
            </linearGradient>
          </defs>
          {geometry.area ? <path className="mem-spark__area" d={geometry.area} fill="url(#mem-spark-fill)" /> : null}
          {geometry.line ? <path className="mem-spark__line" d={geometry.line} vectorEffect="non-scaling-stroke" /> : null}
        </svg>
        {geometry.last ? (
          <span className="mem-spark__head-dot" style={{ left: `${(geometry.last.x / WIDTH) * 100}%`, top: `${(geometry.last.y / HEIGHT) * 100}%` }} aria-hidden="true">
            <i key={samples} className="mem-spark__ping" />
          </span>
        ) : null}
      </div>
    </figure>
  );
}
