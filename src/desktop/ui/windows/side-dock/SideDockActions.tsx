import { usePluginNames } from "../../features/plugin-kernel/pluginNames";
import { PluginIcon } from "../../features/plugin-kernel/PluginIcon";
import { localizedTitle, packageLabel } from "../../features/plugin-kernel/slotTitle";
import type { SlotEntry, SideDockActionMeta, SideDockActionProps } from "../../features/plugin-kernel/slots";
import { useLocale, useTranslation, type Translations } from "../../i18n";
import type { SideDockEdge } from "../../lib/settings/sideDocks";
import "./SideDockActions.css";

type ActionEntry = SlotEntry<SideDockActionProps, SideDockActionMeta>;

function actionLabel(entry: ActionEntry, t: Translations, locale: string, pluginName: string | null): string {
  if (typeof entry.label === "function") {
    if (!entry.external) {
      try {
        return entry.label(t);
      } catch (error) {
        console.error(`[slot side-dock.action/v1] could not name ${entry.id}`, error);
      }
    }
  } else {
    const named = localizedTitle(entry.label, locale);
    if (named) return named;
  }
  return pluginName ?? packageLabel(entry.owner);
}

function runAction(entry: ActionEntry, edge: SideDockEdge) {
  const fail = (error: unknown) => console.error(`[slot side-dock.action/v1] ${entry.id} from ${entry.owner} failed`, error);
  try {
    void Promise.resolve(entry.run({ edge })).catch(fail);
  } catch (error) {
    fail(error);
  }
}

export function SideDockActions({
  edge,
  entries,
  afterPages,
  showLabel,
  iconSize,
}: {
  edge: SideDockEdge;
  entries: readonly ActionEntry[];
  afterPages: boolean;
  showLabel: boolean;
  iconSize: number;
}) {
  const t = useTranslation();
  const { locale } = useLocale();
  const pluginNames = usePluginNames();
  return entries.map((entry, index) => {
    const title = pluginNames.get(entry.owner);
    const label = actionLabel(entry, t, locale, title ? localizedTitle(title, locale) : null);
    return (
      <button
        key={`${entry.owner}\n${entry.id}`}
        type="button"
        className="side-dock-strip__btn side-dock-strip__btn--action"
        data-first-action={afterPages && index === 0 ? "true" : undefined}
        data-plugin={entry.external ? entry.owner : undefined}
        title={label}
        aria-label={label}
        onClick={() => runAction(entry, edge)}
      >
        <span className="side-dock-strip__icon">
          <PluginIcon icon={entry.component} label={label} size={iconSize} strokeWidth={1.6} owner={entry.owner} />
        </span>
        {showLabel && <span className="side-dock-strip__label">{label}</span>}
      </button>
    );
  });
}
