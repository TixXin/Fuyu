import { IslandHoverCard } from "../../components/IslandHoverCard";
import { useTranslation } from "../../i18n";
import type { AgentUsageRingStyle, AgentUsageSource } from "./agentSettings";
import { creditParts, peakCell, SourceIcon, UsageValue, useLineHover, useWindowCells, type UsageToggle } from "./UsageBits";
import { isStale, USAGE_SOURCE_LABELS, type UsageLine, type UsageView } from "./usage";
import { ringArcColor, ringArcSpecs, ringExtraCount, ringGeometry, type RingArcSpec } from "./usageRings";
import "./AgentUsageRings.css";

function RingSvg({ source, arcs, size, strokeWidth }: { source: AgentUsageSource; arcs: readonly RingArcSpec[]; size: number; strokeWidth: number }) {
  const center = size / 2;
  const coreRadius = Math.max(0, (size - strokeWidth) / 2 - strokeWidth * 0.65);

  return (
    <svg className="agent-usage-ring__svg" width={size} height={size} viewBox={`0 0 ${size} ${size}`} aria-hidden="true">
      <circle className="agent-usage-ring__core" cx={center} cy={center} r={coreRadius} />
      {arcs.map((arc, index) => {
        const color = ringArcColor(source, arc.used);
        if (arc.kind === "circle") {
          return (
            <g key={index} transform={`rotate(-90 ${arc.cx} ${arc.cy})`}>
              <circle className="agent-usage-ring__track" cx={arc.cx} cy={arc.cy} r={arc.r} strokeWidth={arc.strokeWidth} />
              {arc.dash > 0 && (
                <circle
                  className="agent-usage-ring__arc"
                  cx={arc.cx}
                  cy={arc.cy}
                  r={arc.r}
                  pathLength={100}
                  strokeWidth={arc.strokeWidth}
                  strokeDasharray={`${arc.dash.toFixed(1)} 105`}
                  style={{ stroke: color }}
                />
              )}
            </g>
          );
        }
        return (
          <g key={index}>
            <path className="agent-usage-ring__track" d={arc.d} strokeWidth={arc.strokeWidth} />
            {arc.dash > 0 && (
              <path
                className="agent-usage-ring__arc"
                d={arc.d}
                pathLength={100}
                strokeWidth={arc.strokeWidth}
                strokeDasharray={`${arc.dash.toFixed(1)} 105`}
                style={{ stroke: color }}
              />
            )}
          </g>
        );
      })}
    </svg>
  );
}

export function AgentUsageRings({ lines, now, view, onToggle }: { lines: readonly UsageLine[]; now: number; view: UsageView; onToggle?: UsageToggle }) {
  const text = useTranslation().agent.usage;
  const cellsOf = useWindowCells();
  const hover = useLineHover();
  const ringStyle: AgentUsageRingStyle = view.ringStyle ?? "hoverExpand";
  const geometry = ringGeometry(ringStyle);
  const quotaLines = lines.filter((line): line is Extract<UsageLine, { usage: NonNullable<UsageLine["usage"]> }> => Boolean(line.usage));
  const creditLines = lines.filter((line): line is Extract<UsageLine, { credit: NonNullable<UsageLine["credit"]> }> => !line.usage);

  return (
    <div className={`agent-usage-rings agent-usage-rings--${ringStyle}`} data-ring-style={ringStyle}>
      {quotaLines.map((line) => {
        const label = text.of(USAGE_SOURCE_LABELS[line.source]);
        const cells = cellsOf(line.usage);
        const peak = peakCell(cells, line.usage);
        if (!peak) return null;
        const stale = isStale(line.usage, now);
        const arcs = ringArcSpecs(cells.map((cell) => cell.window.used), ringStyle);
        const extra = ringExtraCount(cells.length, ringStyle);
        const itemClass = [
          "agent-usage-ring",
          ringStyle === "hoverExpand" ? "agent-usage-ring--expandable" : "",
          stale ? "agent-usage-ring--stale" : "",
        ].filter(Boolean).join(" ");

        return (
          <IslandHoverCard key={line.source} lines={hover(line, now)} alignTo=":scope" anchorClassName="agent-usage-ring__hover">
            <span className={itemClass} role="status" aria-label={`${label} ${peak.label} ${Math.round(peak.window.used)}%`}>
              <span className="agent-usage-ring__glyph" style={{ width: geometry.size, height: geometry.size }}>
                <RingSvg source={line.source} arcs={arcs} size={geometry.size} strokeWidth={geometry.strokeWidth} />
                <span className="agent-usage-ring__icon">
                  <SourceIcon source={line.source} size={geometry.iconSize} onToggle={onToggle} />
                </span>
                {stale && <span className="agent-usage-ring__stale" role="img" aria-label={text.stale} />}
                {extra > 0 && <span className="agent-usage-ring__pip" aria-hidden="true">+{extra}</span>}
              </span>
              {ringStyle === "withNumber" && <UsageValue used={peak.window.used} />}
              {ringStyle === "hoverExpand" && (
                <span className="agent-usage-ring__expand" aria-hidden="true">
                  {cells.slice(0, 2).map((cell, index) => (
                    <span key={cell.key} className="agent-usage-ring__expand-cell">
                      {index > 0 && <span className="agent-usage-ring__expand-sep">·</span>}
                      <span className="agent-usage-ring__expand-label">{cell.label}</span>
                      <UsageValue used={cell.window.used} />
                    </span>
                  ))}
                  {cells.length > 2 && <span className="agent-usage-ring__expand-more">+{cells.length - 2}</span>}
                </span>
              )}
            </span>
          </IslandHoverCard>
        );
      })}
      {quotaLines.length > 0 && creditLines.length > 0 && ringStyle !== "dockTray" && (
        <span className="agent-usage-rings__divider" aria-hidden="true" />
      )}
      {creditLines.length > 0 && (
        <span className={`agent-usage-rings__tail${ringStyle === "dockTray" ? " agent-usage-rings__tail--push" : ""}`}>
          {creditLines.map((line) => {
            const label = text.of(USAGE_SOURCE_LABELS[line.source]);
            const parts = creditParts(line.credit, text);
            return (
              <IslandHoverCard key={line.source} lines={hover(line, now)} alignTo=":scope" anchorClassName="agent-usage-ring__hover">
                <span className="agent-usage-ring__credit" role="status" aria-label={`${label} ${parts.full}`}>
                  <SourceIcon source={line.source} size={13} onToggle={onToggle} />
                  <strong className="agent-usage-ring__money">{parts.value}</strong>
                  {line.credit.kind === "credits" && <span className="agent-usage-ring__unit">{parts.unit}</span>}
                </span>
              </IslandHoverCard>
            );
          })}
        </span>
      )}
    </div>
  );
}
