import { useMemo } from "react";
import { useTranslation } from "../../../i18n";
import { builtinConfigBoolean, disabledBuiltinIds } from "../../../features/plugin-kernel/builtinSwitches";
import { collectCollapsedLayoutItems, isCollapsedItemHiddenByAvailability } from "../../../features/plugin-kernel/layoutPreviewRegistry";
import { useBuiltinPlugins } from "../../../features/plugin-kernel/useBuiltinPlugins";
import { useLayoutAvailability } from "../../../features/plugin-kernel/useLayoutAvailability";
import { arrangeCollapsedItems, filterCollapsedItemEntries } from "../../../lib/settings/collapsedItems";
import { useCollapsedPlacements } from "../../../lib/settings/useCollapsedPlacements";
import { useCollapsedPluginItems } from "../sections/useCollapsedPluginItems";
import "./pluginLayoutPreview";

export type CollapsedLayout = ReturnType<typeof useCollapsedLayout>;

export function useCollapsedLayout() {
  const t = useTranslation();
  const text = t.settings.collapsedItems;
  const { placements: saved, save } = useCollapsedPlacements();
  const plugins = useBuiltinPlugins();
  const { items: pluginItems, pages: pluginPages, widgets: pluginWidgets } = useCollapsedPluginItems();
  const timerName = t.island.timer;
  const batteryName = t.islandWidgets.widgets.battery;
  const peripheralsName = t.islandWidgets.widgets.peripherals;
  const availability = useLayoutAvailability();

  const names = useMemo(() => {
    void availability;
    const disabled = disabledBuiltinIds(plugins);
    const mailOn = builtinConfigBoolean(plugins, "messages", "mail") !== false;
    const entries: [string, string][] = [
      ["status-light", text.item.statusLight],
      ["center", text.item.center],
      ["bar-clock", text.item.clock],
      ["mail", text.item.mail],
      ["update", text.item.update],
    ];
    entries.push(["device-use", text.item.deviceUse], ["caps-lock", text.item.capsLock], ["shelf", text.item.shelf], ["music", text.item.music]);
    entries.push(...collectCollapsedLayoutItems(plugins, t));
    entries.push(["timer", timerName]);
    if (!isCollapsedItemHiddenByAvailability("battery")) entries.push(["battery", batteryName]);
    entries.push(["peripheral-battery", peripheralsName], ["session-count", text.item.sessionCount]);
    const builtin = new Map(filterCollapsedItemEntries(entries, disabled, mailOn));
    for (const [id, name] of pluginItems) if (!builtin.has(id)) builtin.set(id, name);
    return builtin;
  }, [availability, batteryName, peripheralsName, pluginItems, plugins, t, text, timerName]);

  const listed = useMemo(() => [...names.keys()], [names]);
  const placements = useMemo(() => arrangeCollapsedItems(listed, saved), [listed, saved]);
  return { names, listed, placements, saved, save, pluginPages, pluginWidgets };
}
