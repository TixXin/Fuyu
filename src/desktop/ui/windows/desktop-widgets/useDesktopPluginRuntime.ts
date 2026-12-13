import { useEffect, useMemo } from "react";
import { widgetIdOf } from "../../features/desktop-widgets/layout";
import type { DesktopWidgetItem } from "../../features/desktop-widgets/types";
import {
  resolveNeededDesktopPlugins,
  selectDesktopClients,
  widgetMatchesPlugin,
  type PlacedDesktopWidgetRef,
} from "../../features/plugin-kernel/desktopRuntimeFilter";
import { isPluginWaking, useDormantSlots, wakePluginClient } from "../../features/plugin-kernel/dormantSlots";
import { desktopPluginRuntime } from "../../features/plugin-kernel/runtime";
import { useSlotEntries } from "../../features/plugin-kernel/useSlotEntries";
import { desktopIslandWidgetSlot, desktopWidgetSlot } from "./desktopWidgetSlot";

export function useDesktopPluginRuntime(
  visibleWidgets: readonly DesktopWidgetItem[],
  builtinWidgetIds: ReadonlySet<string>,
) {
  const desktopSlotItems = useSlotEntries(desktopWidgetSlot);
  const desktopIslandItems = useSlotEntries(desktopIslandWidgetSlot);
  const dormant = useDormantSlots();

  const placedRefs = useMemo<PlacedDesktopWidgetRef[]>(
    () => visibleWidgets.map((item) => ({ widgetId: widgetIdOf(item), pluginId: item.pluginId })),
    [visibleWidgets],
  );

  const loadedWidgetOwners = useMemo(() => {
    const owners = new Map<string, string>();
    for (const item of desktopSlotItems) if (item.external) owners.set(item.id, item.owner);
    for (const item of desktopIslandItems) if (item.external && !owners.has(item.id)) owners.set(item.id, item.owner);
    return owners;
  }, [desktopIslandItems, desktopSlotItems]);

  const filter = useMemo(
    () => (allClients: Parameters<typeof selectDesktopClients>[0], allDormant: typeof dormant) => {
      const { activePlugins, wakePlugins } = resolveNeededDesktopPlugins(placedRefs, {
        builtinWidgetIds,
        clients: allClients,
        dormant: allDormant,
        loadedWidgetOwners,
      });
      for (const pluginId of wakePlugins) void wakePluginClient(pluginId, "desktop");
      return selectDesktopClients(allClients, activePlugins);
    },
    [builtinWidgetIds, loadedWidgetOwners, placedRefs],
  );

  useEffect(() => {
    void desktopPluginRuntime(filter);
  }, [filter]);

  const isWidgetWaking = (item: DesktopWidgetItem) => {
    const wid = widgetIdOf(item);
    if (item.pluginId && isPluginWaking(item.pluginId)) return true;
    return dormant.some(
      (entry) =>
        widgetMatchesPlugin(wid, entry.plugin, item.pluginId) &&
        (isPluginWaking(entry.plugin) || entry.slots.includes("desktop.widget/v1") || entry.slots.includes("island.widget/v1") || Boolean(entry.desktopWidgets)),
    );
  };

  return { desktopSlotItems, desktopIslandItems, isWidgetWaking };
}
