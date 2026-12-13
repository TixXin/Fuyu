import { SettingsGroup } from "../../components/settings/SettingsGroup";
import { SettingsToggleRow } from "../../components/settings/SettingsToggleRow";
import { useTranslation } from "../../i18n";
import type { IslandSettings } from "../../lib/settings/types";
import { useSideDocks } from "../../lib/settings/useSideDocks";
import { useCollapsedPluginItems } from "./sections/useCollapsedPluginItems";
import { SideDockSettingsSection } from "./island-layout/SideDockSettingsSection";
import { useIslandPageRows } from "./island-layout/useIslandPageRows";

export function SideDocksSettingsPage({ settings }: { settings: IslandSettings }) {
  const text = useTranslation().settings.islandPages.sideDocks;
  const { pages } = useCollapsedPluginItems();
  const { rows, layout, save } = useIslandPageRows(settings, pages);
  const { settings: sideDocks, save: saveSideDocks } = useSideDocks();
  const on = sideDocks.left.enabled || sideDocks.right.enabled;

  return (
    <div className="settings-stack">
      <SettingsGroup title={text.title} hint={text.hint} footer={on ? undefined : text.offNote}>
        <SettingsToggleRow
          title={text.zones.left}
          since="off"
          checked={sideDocks.left.enabled}
          onChange={(enabled) => saveSideDocks({ ...sideDocks, left: { ...sideDocks.left, enabled } })}
        />
        <SettingsToggleRow
          title={text.zones.right}
          since="off"
          checked={sideDocks.right.enabled}
          onChange={(enabled) => saveSideDocks({ ...sideDocks, right: { ...sideDocks.right, enabled } })}
        />
      </SettingsGroup>
      {on ? <SideDockSettingsSection rows={rows} layout={layout} save={save} sideDocks={sideDocks} saveSideDocks={saveSideDocks} /> : null}
    </div>
  );
}
