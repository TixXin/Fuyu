import { useLayoutEffect, useMemo, useRef, useState, type CSSProperties, type KeyboardEvent } from "react";
import { IslandHoverCard, type HoverCardLine } from "../../components/IslandHoverCard";
import { useTranslation } from "../../i18n";
import {
  addTokenCounts,
  buildHeatmapGrid,
  computeSourceShare,
  computeTokenOverview,
  formatCompactTokens,
  localDateKey,
  sumTokenCounts,
  TOKEN_HISTORY_RANGES,
  visibleHeatmapWeeks,
  type HeatmapCell,
  type TokenHistoryRange,
  type TokenHistorySource,
} from "./tokenHistory";
import type { TokenHistoryDay, TokenHistoryResponse } from "./token-history/api";
import "./AgentTokenHistory.css";

const SOURCE_NAMES: Record<TokenHistorySource, string> = {
  claude: "Claude Code",
  codex: "Codex",
};

const SOURCE_COLORS: Record<TokenHistorySource, string> = {
  claude: "var(--usage-claude)",
  codex: "var(--usage-codex)",
};

const MAX_HEATMAP_WEEKS = 53;
const EMPTY_DAYS: readonly TokenHistoryDay[] = [];

type TokenHistoryText = ReturnType<typeof useTranslation>["agent"]["usage"]["tokenHistory"];

function buildHeatmapHoverLines(hovered: HeatmapCell | null, text: TokenHistoryText): HoverCardLine[] {
  if (!hovered) return [];
  if (hovered.total <= 0) {
    return [{ text: text.hoverEmpty(hovered.date), muted: true }];
  }
  const merged = addTokenCounts(hovered.claude, hovered.codex);
  const cache = merged.cacheWrite + merged.cacheRead;
  const lines: HoverCardLine[] = [
    { text: text.hoverSummary(hovered.date, formatCompactTokens(hovered.total)) },
    {
      text: text.hoverBreakdown({
        input: formatCompactTokens(merged.input),
        output: formatCompactTokens(merged.output),
        cache: formatCompactTokens(cache),
      }),
      muted: true,
    },
  ];
  const claudeTotal = sumTokenCounts(hovered.claude);
  const codexTotal = sumTokenCounts(hovered.codex);
  if (claudeTotal > 0) {
    lines.push({
      text: text.hoverSource(SOURCE_NAMES.claude, formatCompactTokens(claudeTotal)),
      color: SOURCE_COLORS.claude,
    });
  }
  if (codexTotal > 0) {
    lines.push({
      text: text.hoverSource(SOURCE_NAMES.codex, formatCompactTokens(codexTotal)),
      color: SOURCE_COLORS.codex,
    });
  }
  return lines;
}

export function AgentTokenHistory({
  history,
  nowMs,
}: {
  history: TokenHistoryResponse | null;
  nowMs?: number;
}) {
  const t = useTranslation();
  const text = t.agent.usage.tokenHistory;
  const [range, setRange] = useState<TokenHistoryRange>("1M");
  const [weeks, setWeeks] = useState(MAX_HEATMAP_WEEKS);
  const [hovered, setHovered] = useState<HeatmapCell | null>(null);
  const heatmapRef = useRef<HTMLDivElement>(null);
  const radioRefs = useRef<(HTMLButtonElement | null)[]>([]);

  const days = history?.days ?? EMPTY_DAYS;
  const hasData = days.length > 0;
  const todayKey = localDateKey(nowMs && nowMs > 0 ? nowMs : Date.now());

  useLayoutEffect(() => {
    const node = heatmapRef.current;
    if (!node || !hasData) return;
    const sync = (width: number) => {
      if (width > 0) setWeeks(visibleHeatmapWeeks(width, MAX_HEATMAP_WEEKS));
    };
    sync(node.clientWidth);
    if (typeof ResizeObserver === "undefined") return;
    const observer = new ResizeObserver((entries) => {
      const width = entries[0]?.contentRect.width ?? node.clientWidth;
      sync(width);
    });
    observer.observe(node);
    return () => observer.disconnect();
  }, [hasData]);

  const overview = useMemo(() => computeTokenOverview(days, todayKey), [days, todayKey]);
  const share = useMemo(() => computeSourceShare(days, todayKey, range), [days, todayKey, range]);
  const grid = useMemo(() => buildHeatmapGrid(days, todayKey, weeks), [days, todayKey, weeks]);

  if (!history) return null;

  if (!hasData) {
    if (!history.scanning) return null;
    return (
      <section className="token-history token-history--scanning" data-token-history-state="scanning" aria-live="polite">
        <span className="token-history__scanning-text">{text.scanning}</span>
      </section>
    );
  }

  const overviewItems: { key: TokenHistoryRange; value: number }[] = [
    { key: "1D", value: overview.day },
    { key: "1W", value: overview.week },
    { key: "1M", value: overview.month },
    { key: "1Y", value: overview.year },
  ];

  const onRangeKeyDown = (index: number, event: KeyboardEvent<HTMLButtonElement>) => {
    let nextIndex = -1;
    if (event.key === "ArrowRight") nextIndex = (index + 1) % TOKEN_HISTORY_RANGES.length;
    else if (event.key === "ArrowLeft") nextIndex = (index - 1 + TOKEN_HISTORY_RANGES.length) % TOKEN_HISTORY_RANGES.length;
    else if (event.key === "Home") nextIndex = 0;
    else if (event.key === "End") nextIndex = TOKEN_HISTORY_RANGES.length - 1;
    if (nextIndex < 0) return;
    event.preventDefault();
    setRange(TOKEN_HISTORY_RANGES[nextIndex]);
    radioRefs.current[nextIndex]?.focus();
  };

  const hoverLines = buildHeatmapHoverLines(hovered, text);

  const shareAria = share.slices
    .map((slice) => `${SOURCE_NAMES[slice.source]} ${slice.percent}%`)
    .join(", ");

  return (
    <section className="token-history" data-token-history-state="ready" aria-label={text.overviewTitle}>
      <div className="token-history__section">
        <div className="token-history__head">
          <h3 className="token-history__heading">{text.overviewTitle}</h3>
        </div>
        <div className="token-overview-grid">
          {overviewItems.map((item) => (
            <div key={item.key} className="token-overview-cell" data-period={item.key}>
              <span className="token-overview-cell__label">{text.periods[item.key]}</span>
              <strong className="token-overview-cell__value">{formatCompactTokens(item.value)}</strong>
            </div>
          ))}
        </div>
      </div>

      <div className="token-history__section">
        <div className="token-history__head">
          <h3 className="token-history__heading">{text.shareTitle}</h3>
          <div
            className="token-range-group"
            role="radiogroup"
            aria-label={text.shareRangeLabel}
            data-window-drag="false"
          >
            {TOKEN_HISTORY_RANGES.map((item, index) => {
              const selected = range === item;
              return (
                <button
                  key={item}
                  ref={(node) => {
                    radioRefs.current[index] = node;
                  }}
                  type="button"
                  role="radio"
                  aria-checked={selected}
                  tabIndex={selected ? 0 : -1}
                  data-range={item}
                  data-window-drag="false"
                  className={`token-range-group__btn${selected ? " token-range-group__btn--active" : ""}`}
                  onClick={() => setRange(item)}
                  onKeyDown={(event) => onRangeKeyDown(index, event)}
                >
                  {item}
                </button>
              );
            })}
          </div>
        </div>

        {share.slices.length === 0 ? (
          <div className="token-share__empty">{text.shareEmpty}</div>
        ) : (
          <>
            <div className="token-share__bar" role="img" aria-label={shareAria}>
              {share.slices.map((slice) => (
                <div
                  key={slice.source}
                  className={`token-share__segment token-share__segment--${slice.source}`}
                  style={{ flexGrow: Math.max(slice.share, 0.04) }}
                  data-source={slice.source}
                  data-percent={slice.percent}
                >
                  {slice.share >= 0.24 ? (
                    <>
                      <span className="token-share__seg-name">{SOURCE_NAMES[slice.source]}</span>
                      <span className="token-share__seg-pct">{slice.percent}%</span>
                    </>
                  ) : slice.share >= 0.1 ? (
                    <span className="token-share__seg-pct">{slice.percent}%</span>
                  ) : null}
                </div>
              ))}
            </div>

            <div className="token-share__footer">
              <div className="token-share__legend">
                {share.slices.map((slice) => (
                  <span key={slice.source} className="token-share__legend-item">
                    <i
                      className="token-share__dot"
                      style={{ background: SOURCE_COLORS[slice.source] }}
                      aria-hidden="true"
                    />
                    <span className="token-share__legend-name">{SOURCE_NAMES[slice.source]}</span>
                    <span className="token-share__legend-pct">{slice.percent}%</span>
                  </span>
                ))}
              </div>
              <span className="token-share__total">
                {formatCompactTokens(share.total)} {text.tokensUnit}
              </span>
            </div>
          </>
        )}
      </div>

      <div className="token-history__section">
        <div className="token-history__head">
          <h3 className="token-history__heading">{text.activityTitle}</h3>
        </div>
        <div ref={heatmapRef} className="token-heatmap">
          <IslandHoverCard
            lines={hoverLines}
            alignTo=".token-heatmap__grid"
            delayMs={80}
            suppressed={hovered === null}
            anchorClassName="token-heatmap__hover"
          >
            <div
              className="token-heatmap__grid"
              role="img"
              aria-label={text.activityLabel(grid.weeks)}
              style={{ "--heatmap-weeks": grid.weeks } as CSSProperties}
              onPointerLeave={() => setHovered(null)}
            >
              {grid.columns.map((column, colIndex) =>
                column.map((cell) =>
                  cell.future ? (
                    <span
                      key={`${colIndex}-${cell.date}`}
                      className="token-heatmap__cell token-heatmap__cell--future"
                      aria-hidden="true"
                    />
                  ) : (
                    <span
                      key={cell.date}
                      className="token-heatmap__cell"
                      data-level={cell.level}
                      data-date={cell.date}
                      onPointerEnter={() => setHovered(cell)}
                    />
                  ),
                ),
              )}
            </div>
          </IslandHoverCard>
          <div
            className="token-heatmap__months"
            style={{ "--heatmap-weeks": grid.weeks } as CSSProperties}
            aria-hidden="true"
          >
            {grid.monthLabels.map((item) => {
              const span = Math.min(4, Math.max(1, grid.weeks - item.column));
              return (
                <span
                  key={`${item.column}-${item.month}`}
                  className="token-heatmap__month"
                  style={{ gridColumn: `${item.column + 1} / span ${span}` }}
                >
                  {text.months[item.month]}
                </span>
              );
            })}
          </div>
        </div>
      </div>
    </section>
  );
}
