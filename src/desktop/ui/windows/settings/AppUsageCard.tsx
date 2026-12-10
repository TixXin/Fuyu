import { Cpu } from "lucide-react";
import { useTranslation } from "../../i18n";
import { SettingsInfoHint } from "../../components/settings/SettingsInfoHint";
import { isMacOS } from "../../lib/platform";
import { formatPercent, type ProcessKind } from "./appUsage";
import { megabytes } from "./pluginDisplay";
import { memoryShares } from "./pluginMonitorModel";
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
  const activeGroups = (summary?.groups ?? []).filter((group) => group.count > 0);
  const shares = summary ? memoryShares(activeGroups, summary.memoryBytes) : [];

  return (
    <section className="plugin-card monitor-card app-usage" data-app-usage={summary ? "ready" : failed ? "failed" : "loading"}>
      <header className="monitor-card__head">
        <div className="monitor-card__title-wrap">
          <span className="monitor-card__icon monitor-card__icon--accent" aria-hidden="true">
            <Cpu size={15} strokeWidth={2.1} />
          </span>
          <div className="monitor-card__titles">
            <h3 className="monitor-card__title">
              {text.title}
              <SettingsInfoHint content={<span data-usage-reference="">{isMacOS ? text.referenceMac : text.reference}</span>} />
            </h3>
            <span className="monitor-card__sub">{text.note}</span>
          </div>
        </div>
        {summary && summary.count > 0 ? <span className="monitor-chip">{text.processes(summary.count)}</span> : null}
      </header>
      {failed && !summary?.count ? (
        <p className="plugin-diag__status">{text.unavailable}</p>
      ) : (
        <>
          <div className="plugin-metrics monitor-kpis">
            <div className="plugin-metric monitor-kpi" title={cpuTitle}>
              <span>{text.cpu}</span>
              <b data-usage="cpu">{cpu === null ? text.measuring : formatPercent(cpu)}</b>
            </div>
            <div className="plugin-metric monitor-kpi" title={isMacOS ? text.memoryTitleMac : text.memoryTitle}>
              <span>{text.memory}</span>
              <b data-usage="memory">{summary ? megabytes(summary.memoryBytes) : text.measuring}</b>
            </div>
          </div>
          {shares.length > 0 ? (
            <div className="app-usage__bar" aria-hidden="true">
              {shares.map((share) => (
                <i
                  key={share.kind}
                  className={`app-usage__seg app-usage__seg--${share.kind}`}
                  style={{ width: `${Math.max(share.percent, 2)}%` }}
                />
              ))}
            </div>
          ) : null}
          <div className="app-usage__groups">
            {activeGroups.map((group) => {
              const pct = summary && summary.memoryBytes > 0 ? Math.round((group.memoryBytes / summary.memoryBytes) * 100) : null;
              return (
                <div className="app-usage__row" key={group.kind} data-usage-group={group.kind}>
                  <span className="app-usage__name">
                    <i className={`app-usage__swatch app-usage__seg--${group.kind}`} aria-hidden="true" />
                    <span className="app-usage__name-text">{groupName(group.kind)}</span>
                  </span>
                  <span className="app-usage__count">{text.processes(group.count)}</span>
                  <span className="app-usage__num">{formatPercent(group.cpuPercent)}</span>
                  <span className="app-usage__num app-usage__mem">
                    {megabytes(group.memoryBytes)}
                    {pct !== null ? <em className="app-usage__pct">{pct}%</em> : null}
                  </span>
                </div>
              );
            })}
          </div>
        </>
      )}
    </section>
  );
}
