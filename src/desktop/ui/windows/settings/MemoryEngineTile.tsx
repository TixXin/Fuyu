import { useState } from "react";
import { ChevronDown, Puzzle } from "lucide-react";
import { useTranslation } from "../../i18n";
import { formatPercent } from "./appUsage";
import { megabytes } from "./pluginDisplay";
import { hostMemorySegments } from "./pluginMonitorModel";
import type { PluginHostView } from "./usePluginHostStatus";

function duration(ms: number) {
  const seconds = Math.max(0, Math.floor(ms / 1000));
  const h = Math.floor(seconds / 3600);
  const m = Math.floor((seconds % 3600) / 60);
  return h > 0 ? `${h}h ${m}m` : m > 0 ? `${m}m ${seconds % 60}s` : `${seconds}s`;
}

export function MemoryEngineTile({ view, hostOff, now, bytes, cpu, share }: {
  view: PluginHostView;
  hostOff: boolean;
  now: number;
  bytes: number | null;
  cpu: number | null;
  share: number;
}) {
  const t = useTranslation().settings.pluginHost;
  const text = t.page.diagnostics;
  const [details, setDetails] = useState(false);
  const { host, connection, memory } = view;
  const open = !hostOff && connection === "open" && host !== null;
  const tone = hostOff ? "off" : open ? "ok" : connection === "connecting" || connection === "reconnecting" ? "wait" : "bad";
  const measured = memory && host && memory.pid === host.pid ? memory.bytes : null;
  const shown = bytes !== null && bytes > 0 ? bytes : open ? measured ?? host.rssBytes : null;
  const external = open && typeof host.externalBytes === "number" && host.externalBytes > 0 ? host.externalBytes : null;
  const segments = open && shown && host.heapUsedBytes > 0 ? hostMemorySegments(host.heapUsedBytes, external ?? undefined, shown) : null;

  return (
    <div className={`mem-tile mem-tile--engine mem-tile--${tone}`} data-usage-group="engine" data-process={hostOff ? "off" : connection}>
      <div className="mem-tile__head">
        <span className="mem-tile__icon" aria-hidden="true"><Puzzle size={14} strokeWidth={2.1} /></span>
        <span className="mem-tile__name">{text.engine}</span>
        <span className={`mem-tile__state mem-tile__state--${tone}`}>{hostOff ? t.states.disabled : text.states[connection]}</span>
      </div>
      <div className="mem-tile__figures">
        <b className="mem-tile__value" data-usage="engine">{shown === null ? "–" : megabytes(shown)}</b>
        <span className="mem-tile__cpu">{t.cpu} {formatPercent(cpu)}</span>
      </div>
      <span className="mem-tile__share" aria-hidden="true"><i style={{ width: `${Math.round(share * 100)}%` }} /></span>
      {hostOff ? (
        <p className="mem-tile__note">{text.hostOff}</p>
      ) : open ? (
        <>
          <p className="mem-tile__note">{text.engineNote} · {t.uptime} {duration(now - host.startedAt)}</p>
          <button type="button" className="mem-tile__more" aria-expanded={details} data-action="engine-details" onClick={() => setDetails((value) => !value)}>
            {details ? text.hideDetails : text.details}
            <ChevronDown className={details ? "mem-tile__chevron mem-tile__chevron--open" : "mem-tile__chevron"} size={12} strokeWidth={2.2} aria-hidden="true" />
          </button>
          {details ? (
            <div className="mem-tile__details" data-engine-details="">
              <span>{text.processDetail(host.pid, host.node)}{host.dev ? ` · ${t.devMode}` : ""}</span>
              {segments ? (
                <>
                  <span className="mem-tile__heap-track" aria-hidden="true">
                    <i className="mem-tile__heap-js" style={{ width: `${Math.max(Math.round(segments.heapPct), 2)}%` }} />
                    {segments.externalPct > 0 ? <i className="mem-tile__heap-ext" style={{ width: `${Math.max(Math.round(segments.externalPct), 2)}%` }} /> : null}
                  </span>
                  <span>{text.heapInside(megabytes(host.heapUsedBytes), external === null ? null : megabytes(external))}</span>
                </>
              ) : null}
            </div>
          ) : null}
        </>
      ) : (
        <p className="mem-tile__note">{text.engineNote}</p>
      )}
    </div>
  );
}
