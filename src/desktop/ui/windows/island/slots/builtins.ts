import { createWatchedBuiltinLoader } from "../../../features/plugin-kernel/LazyBuiltinSlot";
import { windowSlots } from "../../../features/plugin-kernel/slots";
import { fuyuPanel, loadCustomPanels } from "../../../lib/settings/customPanels";
import "../IslandSummary.css";
import "./pageBuiltins";
import { ensureWidgetsForIds } from "./widgetBuiltins";
import { registerBuiltinRunners } from "./runnerBuiltins";
import { TIED_SLOT_ORDER } from "./runnerManifest";
import { islandLoader, lineLoader, overlayLoader, runnerLoader, sideLoader } from "./pluginFiles";

let tiedOrderReserved = false;

function reserveTiedSlotOrder(): void {
  if (tiedOrderReserved) return;
  tiedOrderReserved = true;
  const registry = windowSlots("island");
  for (const entry of TIED_SLOT_ORDER) {
    registry.reserve(entry.slot, entry.id, entry.owner);
  }
}

registerBuiltinRunners();
reserveTiedSlotOrder();

const islandWatcher = createWatchedBuiltinLoader([islandLoader, runnerLoader, lineLoader, overlayLoader, sideLoader]);

export function ensureIslandBuiltins(options?: { useCacheBeforeReady?: boolean }): Promise<void> {
  return islandWatcher.ensure(options);
}

export function prewarmHomePanelWidgets(): Promise<void> {
  const ids = fuyuPanel(loadCustomPanels()).items.map((item) => item.widget);
  return ensureWidgetsForIds(ids);
}
