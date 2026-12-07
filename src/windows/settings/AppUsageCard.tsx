import { useTranslation } from "../../i18n";
import { isMacOS } from "../../lib/platform";
import { formatPercent, type ProcessKind } from "./appUsage";
import { megabytes } from "./pluginDisplay";
import { useAppUsage } from "./useAppUsage";
import "./AppUsageCard.css";

function cores() {
  return Math.max(1, typeof navigator === "undefined" ? 1 : navigator.hardwareConcurrency || 1);
}

export function AppUsageCard() {
  const text = useTranslation().settings.pluginHost.page.diagnostics.self;
  const { summary, failed } = useAppUsage();
  const groupName = (kind: ProcessKind) => (kind === "webview" && isMacOS ? text.webviewMac : text.groups[kind]);
  const cpu = summary?.cpuPercent ?? null;
  const cpuTitle = cpu === null ? undefined : text.cpuTitle(cores(), formatPercent(cpu / cores()));

  return (
    <>
      <h3 className="plugin-page__heading">{text.title}<span className="plugin-page__heading-meta">{text.note}</span></h3>
      <div className="plugin-card plugin-card--pad app-usage" data-app-usage={summary ? "ready" : failed ? "failed" : "loading"}>
        {failed && !summary?.count ? <p className="plugin-diag__intro">{text.unavailable}</p> : (
          <>
            <div className="plugin-metrics">
              <div className="plugin-metric" title={cpuTitle}><span>{text.cpu}</span><b data-usage="cpu">{cpu === null ? text.measuring : formatPercent(cpu)}</b></div>
              <div className="plugin-metric" title={isMacOS ? text.memoryTitleMac : text.memoryTitle}><span>{text.memory}</span><b data-usage="memory">{summary ? megabytes(summary.memoryBytes) : text.measuring}</b></div>
            </div>
            <div className="app-usage__groups">
              {(summary?.groups ?? []).filter((group) => group.count > 0).map((group) => (
                <div className="app-usage__row" key={group.kind} data-usage-group={group.kind}>
                  <span className="app-usage__name">{groupName(group.kind)}</span>
                  <span className="app-usage__count">{text.processes(group.count)}</span>
                  <span className="app-usage__num">{formatPercent(group.cpuPercent)}</span>
                  <span className="app-usage__num">{megabytes(group.memoryBytes)}</span>
                </div>
              ))}
            </div>
          </>
        )}
        <p className="plugin-diag__intro app-usage__reference">{isMacOS ? text.referenceMac : text.reference}</p>
      </div>
    </>
  );
}
