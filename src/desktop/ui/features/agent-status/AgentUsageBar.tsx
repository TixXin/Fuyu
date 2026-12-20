import { useRef } from "react";
import { ChevronRight } from "lucide-react";
import { useTranslation } from "../../i18n";
import { useUiSkin } from "../../lib/theme/useWindowSkin";
import { AgentUsageChips } from "./AgentUsageChips";
import { AgentUsageExpired } from "./AgentUsageExpired";
import { AgentUsageLead } from "./AgentUsageLead";
import { AgentUsageRings } from "./AgentUsageRings";
import { AgentUsageRuler } from "./AgentUsageRuler";
import { AgentUsageStrip } from "./AgentUsageStrip";
import { AgentUsageTable } from "./AgentUsageTable";
import { AgentUsageTiles } from "./AgentUsageTiles";
import type { UsageToggle } from "./UsageBits";
import { expiredLines, usageLines, usageSources, DEFAULT_USAGE_VIEW, type AgentUsages, type UsageLine, type UsageView } from "./usage";
import { useAgentUsages } from "./useAgentUsages";
import { AgentUsageMenu, type UsageViewChange } from "./AgentUsageMenu";
import { WindowResetBellButton } from "./reset-feed/WindowResetBellButton";
import "./AgentUsageBar.css";
import "./AgentUsageLayouts.css";

type LayoutProps = { lines: readonly UsageLine[]; now: number; view: UsageView; onToggle?: UsageToggle };

function UsageLayout({ lines, now, view, onToggle }: LayoutProps) {
  switch (view.layout ?? "chips") {
    case "strip":
      return <AgentUsageStrip lines={lines} now={now} view={view} onToggle={onToggle} />;
    case "rings":
      return <AgentUsageRings lines={lines} now={now} view={view} onToggle={onToggle} />;
    case "tiles":
      return <AgentUsageTiles lines={lines} now={now} view={view} onToggle={onToggle} />;
    case "lead":
      return <AgentUsageLead lines={lines} now={now} view={view} onToggle={onToggle} />;
    case "ruler":
      return <AgentUsageRuler lines={lines} now={now} view={view} onToggle={onToggle} />;
    case "table":
      return <AgentUsageTable lines={lines} now={now} view={view} onToggle={onToggle} />;
    default:
      return <AgentUsageChips lines={lines} now={now} view={view} onToggle={onToggle} />;
  }
}

export function AgentUsageBar({ usages: given, view = DEFAULT_USAGE_VIEW, onViewChange, onToggle, onOpenOverview }: { usages?: AgentUsages; view?: UsageView; onViewChange?: UsageViewChange; onToggle?: UsageToggle; onOpenOverview?: () => void }) {
  const t = useTranslation();
  const skin = useUiSkin();
  const own = useAgentUsages(given === undefined);
  const box = useRef<HTMLDivElement>(null);
  const usages = given ?? own;
  const lines = usageLines(usages, view);
  const expired = expiredLines(usages, view);
  const sources = usageSources(usages, view.agentsOff);
  if (lines.length === 0 && expired.length === 0) {
    if (sources.length === 0) return null;
    return (
      <div className="agent-usage-box agent-usage-box--hidden" data-layout="hidden">
        <p className="agent-usage__all-hidden">{onViewChange ? t.agent.usage.allHiddenMenu : t.agent.usage.allHidden}</p>
        {onViewChange && (
        <span className="agent-usage__menu">
          <WindowResetBellButton usages={usages} hiddenProviders={view.agentsOff ?? []} />
          <AgentUsageMenu view={view} sources={sources} onChange={onViewChange} />
        </span>
      )}
      </div>
    );
  }
  const layout = view.layout ?? "chips";
  const onyxOverview = skin === "onyx" && Boolean(onOpenOverview) && lines.length > 0;
  const overviewAction = lines.length > 0 ? onOpenOverview : undefined;

  return (
    <div
      ref={box}
      className={`agent-usage-box agent-usage-box--${layout}${onyxOverview ? " agent-usage-box--clickable" : ""}`}
      data-layout={layout}
      onContextMenu={onViewChange && ((event) => {
        event.preventDefault();
        box.current?.querySelector<HTMLButtonElement>(".agent-usage__menu-button")?.click();
      })}
    >
      <div
        key={layout}
        className="agent-usage-layout"
        onClick={onyxOverview ? (event) => {
          if ((event.target as HTMLElement).closest("button")) return;
          onOpenOverview?.();
        } : undefined}
      >
        {lines.length > 0 && <UsageLayout lines={lines} now={usages.readAt} view={view} onToggle={onToggle} />}
        {expired.length > 0 && <AgentUsageExpired lines={expired} now={usages.readAt} onToggle={onToggle} />}
      </div>
      {(onViewChange || onyxOverview) && (
        <span className="agent-usage__menu">
          {onyxOverview && (
            <button
              type="button"
              className="agent-usage__overview-trigger"
              data-window-drag="false"
              aria-label={t.agent.usage.overviewOpen}
              onClick={onOpenOverview}
            >
              <span>{t.agent.usage.overviewShort}</span>
              <ChevronRight size={11} strokeWidth={2.2} aria-hidden="true" />
            </button>
          )}
          {onViewChange && <WindowResetBellButton usages={usages} hiddenProviders={view.agentsOff ?? []} />}
          {onViewChange && <AgentUsageMenu view={view} sources={sources} onChange={onViewChange} onOpenOverview={overviewAction} />}
        </span>
      )}
    </div>
  );
}
