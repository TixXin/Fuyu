import { useMemo } from "react";
import { useIslandHostState } from "../../features/plugin-kernel/islandHostState";
import { FUYU_PAGE_ID } from "../../lib/settings/customPanels";
import { useCustomPanels } from "../../lib/settings/useCustomPanels";
import { isEmptyIslandState } from "./emptyIsland";
import { pageShortcutOrder, type IslandFeatures } from "./features";

export function useIsEmptyIsland(features: IslandFeatures): boolean {
  const { panels } = useCustomPanels();
  const hostState = useIslandHostState();
  return useMemo(() => {
    const savedPanelItemCount = panels.reduce((sum, panel) => sum + panel.items.length, 0);
    return isEmptyIslandState({
      widgetCount: 0,
      pageIds: pageShortcutOrder(features),
      homePageId: FUYU_PAGE_ID,
      savedPanelItemCount,
      installedMarketPluginCount: hostState.installedMarketPluginCount,
      hostStatus: hostState.phase,
    });
  }, [features, hostState.installedMarketPluginCount, hostState.phase, panels]);
}
