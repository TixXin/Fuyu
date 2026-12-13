import { AppWindow, Radar } from "lucide-react";
import { useTranslation } from "../../i18n";
import { SettingsInfoHint } from "../../components/settings/SettingsInfoHint";
import { isMacOS, useDevBuild } from "../../lib/platform";
import { coreUsage, formatPercent, gaugeFill, memoryLevel, memoryTrend, normalFootprintBytes } from "./appUsage";
import { MemoryEngineTile } from "./MemoryEngineTile";
import { MemoryReactor } from "./MemoryReactor";
import { MemorySparkline } from "./MemorySparkline";
import { MemoryVerdict } from "./MemoryVerdict";
import { shares } from "./memorySpark";
import { megabytes } from "./pluginDisplay";
import { useAppUsage } from "./useAppUsage";
import type { PluginHostView } from "./usePluginHostStatus";
import "./MemoryCoreCard.css";
import "./MemoryTiles.css";

function cores() {
  return Math.max(1, typeof navigator === "undefined" ? 1 : navigator.hardwareConcurrency || 1);
}

function splitUnit(label: string) {
  const match = /^(.*?)\s*([A-Za-z]+)$/.exec(label);
  return match ? { value: match[1], unit: match[2] } : { value: label, unit: "" };
}

export function MemoryCoreCard({ view, hostOff, now, heaviest, normalBytes = normalFootprintBytes(isMacOS), devBuild: givenDevBuild, onOpenHeaviest, onFindCulprit }: {
  view: PluginHostView;
  hostOff: boolean;
  now: number;
  heaviest: string | null;
  normalBytes?: number;
  devBuild?: boolean;
  onOpenHeaviest?: () => void;
  onFindCulprit?: () => void;
}) {
  const reportedDevBuild = useDevBuild();
  const t = useTranslation().settings.pluginHost.page.diagnostics;
  const text = t.self;
  const { summary, history, samples, failed } = useAppUsage();
  const core = coreUsage(summary);
  const live = core !== null && !failed;
  const level = core ? memoryLevel(core.memoryBytes, normalBytes) : null;
  const [mainShare, engineShare] = shares([core?.mainBytes ?? 0, core?.engineBytes ?? 0]);
  const cpuTitle = core?.cpuPercent == null ? undefined : text.cpuTitle(cores(), formatPercent(core.cpuPercent / cores()));
  const memory = core ? splitUnit(megabytes(core.memoryBytes)) : null;
  const percent = (value: number) => `${Math.round(value * 100)}%`;

  return (
    <section className={`plugin-card mem-core${live ? " mem-core--live" : ""}`} data-app-usage={core ? "ready" : failed ? "failed" : "loading"}>
      <span className="mem-core__hud" aria-hidden="true" />
      <header className="mem-core__head">
        <div className="mem-core__title-wrap">
          <span className="mem-core__icon" aria-hidden="true"><Radar size={15} strokeWidth={2.1} /></span>
          <div className="mem-core__titles">
            <h3 className="mem-core__title">
              {text.title}
              <SettingsInfoHint content={<span data-usage-reference="">{isMacOS ? text.referenceMac : text.reference}</span>} />
            </h3>
            <span className="mem-core__sub">{text.note}</span>
          </div>
        </div>
        <span className={`mem-core__live${live ? " mem-core__live--on" : ""}`} data-live={live ? "on" : "off"}>
          <i aria-hidden="true" />
          {live ? text.live : text.paused}
        </span>
      </header>

      {failed && !core ? (
        <p className="mem-core__status">{text.unavailable}</p>
      ) : (
        <>
          {level ? <MemoryVerdict level={level} devBuild={givenDevBuild ?? reportedDevBuild} heaviest={heaviest} onOpenHeaviest={onOpenHeaviest} onFindCulprit={onFindCulprit} /> : null}
          <div className="mem-core__body">
            <div className="mem-core__gauge">
              <MemoryReactor fill={core ? gaugeFill(core.memoryBytes, normalBytes) : 0} level={level} live={live}>
                <span className="mem-reactor__label">{text.memory}</span>
                <b className="mem-reactor__value" data-usage="memory" title={isMacOS ? text.memoryTitleMac : text.memoryTitle}>
                  {memory ? <>{memory.value} <small>{memory.unit}</small></> : text.measuring}
                </b>
                <span className="mem-reactor__load" title={cpuTitle}>
                  {text.cpu} <b data-usage="cpu">{core?.cpuPercent == null ? text.measuring : formatPercent(core.cpuPercent)}</b>
                </span>
              </MemoryReactor>
              <div className="mem-split" data-memory-split="">
                <span className="mem-split__bar" aria-hidden="true">
                  <i className="mem-split__part--main" style={{ width: percent(mainShare) }} />
                  <i className="mem-split__part--engine" style={{ width: percent(engineShare) }} />
                </span>
                <span className="mem-split__legend">
                  <span><i className="mem-split__dot mem-split__part--main" aria-hidden="true" />{text.main} {percent(mainShare)}</span>
                  <span><i className="mem-split__dot mem-split__part--engine" aria-hidden="true" />{t.engine} {percent(engineShare)}</span>
                </span>
              </div>
            </div>
            <div className="mem-core__telemetry">
              <MemorySparkline history={history} samples={samples} trend={memoryTrend(history)} live={live} normalBytes={normalBytes} />
              <div className="mem-core__tiles">
                <div className="mem-tile mem-tile--main" data-usage-group="main">
                  <div className="mem-tile__head">
                    <span className="mem-tile__icon" aria-hidden="true"><AppWindow size={14} strokeWidth={2.1} /></span>
                    <span className="mem-tile__name">{text.main}</span>
                  </div>
                  <div className="mem-tile__figures">
                    <b className="mem-tile__value" data-usage="main">{core ? megabytes(core.mainBytes) : "–"}</b>
                    <span className="mem-tile__cpu">{text.cpu} {formatPercent(core?.mainCpu ?? null)}</span>
                  </div>
                  <span className="mem-tile__share" aria-hidden="true"><i style={{ width: percent(mainShare) }} /></span>
                  <p className="mem-tile__note">{text.mainNote}</p>
                </div>
                <MemoryEngineTile view={view} hostOff={hostOff} now={now} bytes={core?.engineBytes ?? null} cpu={core?.engineCpu ?? null} share={engineShare} />
              </div>
            </div>
          </div>
        </>
      )}
    </section>
  );
}
