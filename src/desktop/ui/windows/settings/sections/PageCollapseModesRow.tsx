import { SettingsRow } from "../../../components/settings/SettingsRow";
import { SettingsSelect } from "../../../components/settings/SettingsSelect";
import { useTranslation } from "../../../i18n";
import { COLLAPSE_MODES } from "../../../lib/settings/settingsLimits";
import type { CollapseMode, IslandSettings } from "../../../lib/settings/types";
import { useIslandPageRows } from "../island-layout/useIslandPageRows";
import { useCollapsedPluginItems } from "./useCollapsedPluginItems";
import "./PageCollapseModesRow.css";

type PageCollapseChoice = "global" | CollapseMode;

export function PageCollapseModesRow({
  settings,
  update,
}: {
  settings: IslandSettings;
  update: (patch: Partial<IslandSettings>) => void;
}) {
  const expand = useTranslation().settings.expand;
  const { pages } = useCollapsedPluginItems();
  const { rows } = useIslandPageRows(settings, pages);
  const availablePages = rows.filter((row) => !row.off && !row.hidden);
  if (availablePages.length === 0) return null;

  const options: { value: PageCollapseChoice; label: string }[] = [
    { value: "global", label: expand.collapseModeFollowGlobal },
    ...COLLAPSE_MODES.map((value) => ({ value, label: expand.collapseModeOptions[value] })),
  ];

  const choose = (pageId: string, value: PageCollapseChoice) => {
    const next = { ...settings.pageCollapseModes };
    if (value === "global") delete next[pageId];
    else next[pageId] = value;
    update({ pageCollapseModes: next });
  };

  return (
    <SettingsRow indent title={expand.pageCollapseModes} hint={expand.pageCollapseModesHint}>
      <div className="page-collapse-modes" role="list" aria-label={expand.pageCollapseModes}>
        {availablePages.map((row) => {
          const current: PageCollapseChoice = settings.pageCollapseModes[row.id] ?? "global";
          return (
            <div key={row.id} className="page-collapse-modes__item" role="listitem">
              <span className="page-collapse-modes__name">{row.name}</span>
              <div className="page-collapse-modes__control">
                <SettingsSelect<PageCollapseChoice>
                  value={current}
                  options={options}
                  ariaLabel={`${row.name} · ${expand.collapseMode}`}
                  onChange={(value) => choose(row.id, value)}
                />
              </div>
            </div>
          );
        })}
      </div>
    </SettingsRow>
  );
}
