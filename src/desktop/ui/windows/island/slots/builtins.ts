import { preloadedIslandRoots } from "virtual:fuyu-island-bundles";
import { createWatchedBuiltinLoader } from "../../../features/plugin-kernel/LazyBuiltinSlot";
import { fuyuPanel, loadCustomPanels } from "../../../lib/settings/customPanels";
import "../IslandSummary.css";
import "./reserveIslandSlots";
import "virtual:fuyu-island-default";
import { islandFeatureLoader } from "./pluginFiles";
import { ensureWidgetsForIds } from "./widgetBuiltins";

islandFeatureLoader.markLoaded(preloadedIslandRoots);

const islandWatcher = createWatchedBuiltinLoader([islandFeatureLoader]);

export function ensureIslandBuiltins(options?: { useCacheBeforeReady?: boolean }): Promise<void> {
  return islandWatcher.ensure(options);
}

export function prewarmHomePanelWidgets(): Promise<void> {
  const ids = fuyuPanel(loadCustomPanels()).items.map((item) => item.widget);
  return ensureWidgetsForIds(ids);
}
