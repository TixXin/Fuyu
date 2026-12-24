import { IslandHoverCard } from "../../components/IslandHoverCard";
import { useTranslation } from "../../i18n";
import type { AgentUsageRingStyle, AgentUsageSource } from "./agentSettings";
import { briefCells, creditParts, CreditUnit, peakCell, SourceIcon, usagePercentLabel, UsageValue, useLineHover, useWindowCells, type UsageToggle } from "./UsageBits";
import { isStale, USAGE_SOURCE_LABELS, type UsageLine, type UsageView } from "./usage";
import { creditRingColor, creditRingSpec, ringArcColor, ringArcSpecs, ringExtraCount, ringGeometry, type RingArcSpec } from "./usageRings";
import "./AgentUsageRings.css";

function RingSvg({ source, arcs, size, strokeWidth, credit = false }: { source: AgentUsageSource; arcs: readonly RingArcSpec[]; size: number; strokeWidth: number; credit?: boolean }) {
  const center = size / 2;
  const coreRadius = Math.max(0, (size - strokeWidth) / 2 - strokeWidth * 0.65);
  const arcClass = credit ? "agent-usage-ring__arc agent-usage-ring__arc--credit" : "agent-usage-ring__arc";

  return (
    <svg className="agent-usage-ring__svg" width={size} height={size} viewBox={`0 0 ${size} ${size}`} aria-hidden="true">
      <circle className="agent-usage-ring__core" cx={center} cy={center} r={coreRadius} />
      {arcs.map((arc, index) => {
        const color = credit ? creditRingColor(source) : ringArcColor(source, arc.used);
        if (arc.kind === "circle") {
          return (
            <g key={index} transform={`rotate(-90 ${arc.cx} ${arc.cy})`}>
              <circle className="agent-usage-ring__track" cx={arc.cx} cy={arc.cy} r={arc.r} strokeWidth={arc.strokeWidth} />
              {arc.dash > 0 && (
                <circle
                  className={arcClass}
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
                className={arcClass}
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
  const show = view.show ?? "used";
  const hover = useLineHover(show);
  const ringStyle: AgentUsageRingStyle = view.ringStyle ?? "hoverExpand";
  const geometry = ringGeometry(ringStyle);

  return (
    <div className={`agent-usage-rings agent-usage-rings--${ringStyle}`} data-ring-style={ringStyle}>
      {lines.map((line) => {
        const label = text.of(USAGE_SOURCE_LABELS[line.source]);
        if (!line.usage) {
          const parts = creditParts(line.credit, text, show);
          const arcs = [creditRingSpec(line.credit, ringStyle, show)];
          const itemClass = [
            "agent-usage-ring",
            "agent-usage-ring--credit",
            ringStyle === "hoverExpand" ? "agent-usage-ring--expandable" : "",
          ].filter(Boolean).join(" ");

          return (
            <IslandHoverCard key={line.source} lines={hover(line, now)} alignTo=":scope" anchorClassName="agent-usage-ring__hover">
              <span className={itemClass} role="status" aria-label={`${label} ${parts.full}`}>
                <span className="agent-usage-ring__glyph" style={{ width: geometry.size, height: geometry.size }}>
                  <RingSvg source={line.source} arcs={arcs} size={geometry.size} strokeWidth={geometry.strokeWidth} credit />
                  <span className="agent-usage-ring__icon">
                    <SourceIcon source={line.source} size={geometry.iconSize} onToggle={onToggle} />
                  </span>
                </span>
                {ringStyle === "withNumber" && (
                  <span className="agent-usage-ring__credit-num">
                    <strong className="agent-usage-ring__money">{parts.value}</strong>
                    {line.credit.kind === "credits" && <CreditUnit parts={parts} className="agent-usage-ring__unit" />}
                  </span>
                )}
                {ringStyle === "hoverExpand" && (
                  <span className="agent-usage-ring__expand-clip" aria-hidden="true">
                    <span className="agent-usage-ring__expand">
                      <strong className="agent-usage-ring__money">{parts.value}</strong>
                      <CreditUnit parts={parts} className="agent-usage-ring__expand-label" />
                    </span>
                  </span>
                )}
              </span>
            </IslandHoverCard>
          );
        }

        const cells = cellsOf(line.usage);
        const peak = peakCell(cells, line.usage);
        if (!peak) return null;
        const stale = isStale(line.usage, now);
        const brief = briefCells(cells, line.usage);
        const arcs = ringArcSpecs(cells.map((cell) => cell.window.used), ringStyle, show === "remaining");
        const extra = ringExtraCount(cells.length, ringStyle);
        const itemClass = [
          "agent-usage-ring",
          ringStyle === "hoverExpand" ? "agent-usage-ring--expandable" : "",
          stale ? "agent-usage-ring--stale" : "",
        ].filter(Boolean).join(" ");

        return (
          <IslandHoverCard key={line.source} lines={hover(line, now)} alignTo=":scope" anchorClassName="agent-usage-ring__hover">
            <span className={itemClass} role="status" aria-label={`${label} ${peak.label} ${usagePercentLabel(peak.window.used, show, text)}`}>
              <span className="agent-usage-ring__glyph" style={{ width: geometry.size, height: geometry.size }}>
                <RingSvg source={line.source} arcs={arcs} size={geometry.size} strokeWidth={geometry.strokeWidth} />
                <span className="agent-usage-ring__icon">
                  <SourceIcon source={line.source} size={geometry.iconSize} onToggle={onToggle} />
                </span>
                {stale && <span className="agent-usage-ring__stale" role="img" aria-label={text.stale} />}
                {extra > 0 && <span className="agent-usage-ring__pip" aria-hidden="true">+{extra}</span>}
              </span>
              {ringStyle === "withNumber" && <UsageValue used={peak.window.used} show={show} />}
              {ringStyle === "hoverExpand" && (
                <span className="agent-usage-ring__expand-clip" aria-hidden="true">
                  <span className="agent-usage-ring__expand">
                    {brief.map((cell, index) => (
                      <span key={cell.key} className="agent-usage-ring__expand-cell">
                        {index > 0 && <span className="agent-usage-ring__expand-sep">·</span>}
                        <span className="agent-usage-ring__expand-label">{cell.label}</span>
                        <UsageValue used={cell.window.used} show={show} />
                      </span>
                    ))}
                    {cells.length > brief.length && <span className="agent-usage-ring__expand-more">+{cells.length - brief.length}</span>}
                  </span>
                </span>
              )}
            </span>
          </IslandHoverCard>
        );
      })}
    </div>
  );
}
