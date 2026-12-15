import { createWatchedBuiltinLoader } from "../../../features/plugin-kernel/LazyBuiltinSlot";
import "../IslandSummary.css";
import "./pageBuiltins";
import "./widgetBuiltins";
import { registerBuiltinRunners } from "./runnerBuiltins";
import { islandLoader, lineLoader, overlayLoader, runnerLoader, sideLoader } from "./pluginFiles";

registerBuiltinRunners();

const islandWatcher = createWatchedBuiltinLoader([islandLoader, runnerLoader, lineLoader, overlayLoader]);
const sideWatcher = createWatchedBuiltinLoader([sideLoader]);

export function ensureIslandBuiltins(): Promise<void> {
  return islandWatcher.ensure();
}

export function ensureIslandSideBuiltins(): Promise<void> {
  return sideWatcher.ensure();
}
