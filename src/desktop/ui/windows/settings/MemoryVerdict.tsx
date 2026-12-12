import { AlertTriangle, CircleCheck, OctagonAlert, RotateCcw, Search, Stethoscope } from "lucide-react";
import { useTranslation } from "../../i18n";
import { restartApp } from "../../lib/crash-report/api";
import type { MemoryLevel } from "./appUsage";

const ICONS = { normal: CircleCheck, high: AlertTriangle, veryHigh: OctagonAlert } as const;

export function MemoryVerdict({ level, devBuild, heaviest, onOpenHeaviest, onFindCulprit }: {
  level: MemoryLevel;
  devBuild: boolean;
  heaviest: string | null;
  onOpenHeaviest?: () => void;
  onFindCulprit?: () => void;
}) {
  const text = useTranslation().settings.pluginHost.page.diagnostics.self;
  const Icon = ICONS[level];
  const act = level !== "normal";
  return (
    <div className={`mem-verdict mem-verdict--${level}`} data-memory-level={level} role="status">
      <span className="mem-verdict__icon" aria-hidden="true"><Icon size={18} strokeWidth={2.1} /></span>
      <div className="mem-verdict__text">
        <b className="mem-verdict__title">{text.verdict[level]}</b>
        <span className="mem-verdict__note">{text.verdictNote[level]}</span>
        {devBuild ? <span className="mem-verdict__dev" data-dev-note="">{text.devNote}</span> : null}
      </div>
      {act ? (
        <div className="mem-verdict__actions">
          {heaviest && onOpenHeaviest ? (
            <button type="button" className="plugin-btn plugin-btn--sm" data-action="memory-open-heaviest" onClick={onOpenHeaviest}>
              <Search size={13} strokeWidth={2.2} aria-hidden="true" />
              {text.openHeaviest(heaviest)}
            </button>
          ) : null}
          {onFindCulprit ? (
            <button type="button" className="plugin-btn plugin-btn--sm" data-action="memory-find-culprit" onClick={onFindCulprit}>
              <Stethoscope size={13} strokeWidth={2.2} aria-hidden="true" />
              {text.findCulprit}
            </button>
          ) : null}
          {level === "veryHigh" ? (
            <button type="button" className="plugin-btn plugin-btn--sm" data-action="memory-restart" onClick={() => void restartApp().catch((error: unknown) => console.error("Failed to restart Fuyu", error))}>
              <RotateCcw size={13} strokeWidth={2.2} aria-hidden="true" />
              {text.restart}
            </button>
          ) : null}
        </div>
      ) : null}
    </div>
  );
}
