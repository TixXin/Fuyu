import { Server } from "lucide-react";
import { useTranslation } from "../../i18n";
import { megabytes, milliseconds } from "./pluginDisplay";
import { hostMemorySegments, type MonitorFilter, type MonitorSummary } from "./pluginMonitorModel";
import type { PluginHostView } from "./usePluginHostStatus";
import "./PluginProcessCard.css";

function duration(ms: number) {
  const seconds = Math.max(0, Math.floor(ms / 1000));
  const h = Math.floor(seconds / 3600);
  const m = Math.floor((seconds % 3600) / 60);
  return h > 0 ? `${h}h ${m}m` : m > 0 ? `${m}m ${seconds % 60}s` : `${seconds}s`;
}

export function PluginProcessCard({ view, hostOff, now, summary, activeFilter, onSelectFilter }: {
  view: PluginHostView;
  hostOff: boolean;
  now: number;
  summary: MonitorSummary;
  activeFilter: MonitorFilter;
  onSelectFilter: (filter: MonitorFilter) => void;
}) {
  const t = useTranslation().settings.pluginHost;
  const text = t.page.diagnostics;
  const { host, connection, memory } = view;
  const open = !hostOff && connection === "open" && host !== null;
  const measured = memory && host && memory.pid === host.pid ? memory : null;
  const memoryKey = measured?.measure ?? "rss";
  const tone = hostOff ? "off" : open ? "ok" : connection === "connecting" || connection === "reconnecting" ? "wait" : "bad";
  const hasHeap = open && host.heapUsedBytes > 0 && host.rssBytes > 0;
  const segments = hasHeap ? hostMemorySegments(host.heapUsedBytes, host.externalBytes, host.rssBytes) : null;
  const hasExternal = open && typeof host.externalBytes === "number" && host.externalBytes > 0;

  const toggleFilter = (next: MonitorFilter) => {
    onSelectFilter(activeFilter === next ? "all" : next);
  };

  return (
    <section className="plugin-card monitor-card monitor-process" data-process={hostOff ? "off" : connection}>
      <header className="monitor-card__head">
        <div className="monitor-card__title-wrap">
          <span className={`monitor-card__icon monitor-card__icon--${tone}`} aria-hidden="true">
            <Server size={15} strokeWidth={2.1} />
          </span>
          <div className="monitor-card__titles">
            <h3 className="monitor-card__title">{text.process}</h3>
            <span className="monitor-card__sub">
              {open ? text.processDetail(host.pid, host.node) : text.processNote}
            </span>
          </div>
        </div>
        <div className="monitor-process__badges">
          {open && host.dev ? <span className="plugin-badge">{t.devMode}</span> : null}
          <span className={`plugin-diag__state plugin-diag__state--${tone}`}>
            {hostOff ? t.states.disabled : text.states[connection]}
          </span>
        </div>
      </header>

      {hostOff ? (
        <p className="plugin-diag__status">{text.hostOff}</p>
      ) : open ? (
        <>
          <div className="plugin-metrics monitor-kpis monitor-kpis--3">
            <div className="plugin-metric monitor-kpi" title={`${t.memoryTitles[memoryKey]}\n${t.memoryNotes[memoryKey]}`}>
              <span>{t.memoryShort}</span>
              <b data-measure={memoryKey}>{megabytes(measured ? measured.bytes : host.rssBytes)}</b>
            </div>
            <div className="plugin-metric monitor-kpi">
              <span>{t.hostCpu}</span>
              <b>{milliseconds(host.cpuMs)}</b>
            </div>
            <div className="plugin-metric monitor-kpi">
              <span>{t.uptime}</span>
              <b>{duration(now - host.startedAt)}</b>
            </div>
          </div>
          {segments ? (
            <div className="monitor-heap">
              <div className="monitor-heap__head">
                <span>{text.heapLabel}</span>
                <span>
                  {hasExternal
                    ? text.heapBreakdown(megabytes(host.heapUsedBytes), megabytes(host.externalBytes!), megabytes(host.rssBytes))
                    : text.heapShare(megabytes(host.heapUsedBytes), megabytes(host.rssBytes))}
                </span>
              </div>
              <div className="monitor-heap__track" aria-hidden="true">
                <i className="monitor-heap__seg--js" style={{ width: `${Math.max(Math.round(segments.heapPct), 2)}%` }} />
                {segments.externalPct > 0 ? <i className="monitor-heap__seg--ext" style={{ width: `${Math.max(Math.round(segments.externalPct), 2)}%` }} /> : null}
              </div>
            </div>
          ) : null}
        </>
      ) : null}

      <div className="monitor-health" role="group" aria-label={text.health.label}>
        <button
          type="button"
          className={`monitor-health__stat${activeFilter === "all" ? " monitor-health__stat--active" : ""}`}
          onClick={() => onSelectFilter("all")}
        >
          <span>{text.health.running}</span>
          <b className="monitor-health__val--ok">{summary.running}</b>
        </button>
        <button
          type="button"
          className={`monitor-health__stat${activeFilter === "plugins" ? " monitor-health__stat--active" : ""}`}
          onClick={() => toggleFilter("plugins")}
        >
          <span>{text.health.plugins}</span>
          <b>{summary.plugins}</b>
        </button>
        <button
          type="button"
          className={`monitor-health__stat${activeFilter === "builtins" ? " monitor-health__stat--active" : ""}`}
          onClick={() => toggleFilter("builtins")}
        >
          <span>{text.health.builtins}</span>
          <b>{summary.builtins}</b>
        </button>
        <button
          type="button"
          className={`monitor-health__stat${activeFilter === "issues" ? " monitor-health__stat--active" : ""}`}
          onClick={() => toggleFilter("issues")}
        >
          <span>{text.health.issues}</span>
          <b className={summary.issues > 0 ? "monitor-health__val--bad" : undefined}>{summary.issues}</b>
        </button>
      </div>
    </section>
  );
}
