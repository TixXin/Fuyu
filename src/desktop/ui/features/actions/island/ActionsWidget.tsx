import { Settings2, Zap } from "lucide-react";
import { clickOnly } from "../../../components/island-widget/clickOnly";
import { CustomPageIcon } from "../../../components/page-icons/CustomPageIcon";
import { useLocale, useTranslation } from "../../../i18n";
import type { IslandWidgetProps } from "../../plugin-kernel/slots";
import { useMirrorDocs, usePicks } from "./picksStore.ts";
import { iconOf, langOf, titleOf } from "./runModel.ts";
import "./ActionsIsland.css";

const TILE = 48;
const GAP = 6;

export type ActionsWidgetProps = IslandWidgetProps & { onRun: (id: string) => void; onManage: (() => void) | null };

export function ActionsWidget({ width, height, onRun, onManage }: ActionsWidgetProps) {
  const t = useTranslation().actions;
  const lang = langOf(useLocale().locale);
  const picks = usePicks();
  const docs = useMirrorDocs();
  const items = picks.widget.map((id) => ({ id, doc: docs.find((item) => item.id === id)?.doc ?? null })).filter((item) => item.doc !== null);
  if (items.length === 0) {
    return (
      <div className="actions-widget actions-widget--empty">
        <Zap size={18} strokeWidth={1.8} aria-hidden="true" />
        <span className="actions-widget__empty">{t.widget.empty}</span>
        {onManage && <button type="button" className="action-prompt__button" onClick={clickOnly(onManage)}>{t.widget.pick}</button>}
      </div>
    );
  }
  const columns = Math.max(1, Math.floor((width - 12 + GAP) / (TILE + GAP)));
  const rows = Math.max(1, Math.floor((height - 12 + GAP) / (TILE + GAP)));
  const capacity = columns * rows - (onManage ? 1 : 0);
  const shown = items.slice(0, Math.max(1, capacity));
  return (
    <div className="actions-widget" style={{ gridTemplateColumns: `repeat(${columns}, minmax(0, 1fr))` }}>
      {shown.map(({ id, doc }) => {
        const title = titleOf(doc, lang, id);
        return (
          <button key={id} type="button" className="actions-widget__tile" title={title} aria-label={`${t.run} ${title}`} onClick={clickOnly(() => onRun(id))}>
            <CustomPageIcon value={iconOf(doc) ?? ""} fallback={Zap} size={18} strokeWidth={1.8} />
            <span className="actions-widget__label">{title}</span>
          </button>
        );
      })}
      {onManage && (
        <button type="button" className="actions-widget__tile actions-widget__tile--manage" title={t.widget.manage} aria-label={t.widget.manage} onClick={clickOnly(onManage)}>
          <Settings2 size={16} strokeWidth={1.8} aria-hidden="true" />
        </button>
      )}
    </div>
  );
}
