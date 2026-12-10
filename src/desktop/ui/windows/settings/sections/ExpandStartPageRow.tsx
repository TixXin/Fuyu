import { SettingsRow } from "../../../components/settings/SettingsRow";
import { SettingsSelect } from "../../../components/settings/SettingsSelect";
import { useTranslation } from "../../../i18n";
import { EXPAND_START_PAGES } from "../../../lib/settings/settingsLimits";
import type { ExpandStartPage, IslandSettings } from "../../../lib/settings/types";
import { useIslandPageRows } from "../island-layout/useIslandPageRows";
import { useCollapsedPluginItems } from "./useCollapsedPluginItems";

export function ExpandStartPageRow({ settings, update }: { settings: IslandSettings; update: (patch: Partial<IslandSettings>) => void }) {
  const expand = useTranslation().settings.expand;
  const { pages } = useCollapsedPluginItems();
  const { rows } = useIslandPageRows(settings, pages);
  const pageOptions = rows.filter((row) => !row.off && !row.hidden).map((row) => ({ value: row.id, label: row.name }));
  const pageId = pageOptions.some((option) => option.value === settings.expandStartPageId) ? settings.expandStartPageId : pageOptions[0]?.value ?? "";
  const choose = (expandStartPage: ExpandStartPage) =>
    update({ expandStartPage, rememberLastPage: expandStartPage === "last", ...(expandStartPage === "fixed" && { expandStartPageId: pageId }) });

  return (
    <>
      <SettingsRow
        title={expand.expandStartPage}
        hint={expand.expandStartPageHint}
        control={
          <SettingsSelect<ExpandStartPage>
            value={settings.expandStartPage}
            options={EXPAND_START_PAGES.map((value) => ({ value, label: expand.expandStartPageOptions[value] }))}
            ariaLabel={expand.expandStartPage}
            onChange={choose}
          />
        }
      />
      {settings.expandStartPage === "fixed" && pageOptions.length > 0 && (
        <SettingsRow
          indent
          title={expand.expandStartPageId}
          control={
            <SettingsSelect<string>
              value={pageId}
              options={pageOptions}
              ariaLabel={expand.expandStartPageId}
              onChange={(expandStartPageId) => update({ expandStartPageId })}
            />
          }
        />
      )}
    </>
  );
}
