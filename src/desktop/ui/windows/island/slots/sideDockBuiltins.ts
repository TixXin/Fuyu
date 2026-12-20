import { createWatchedBuiltinLoader } from "../../../features/plugin-kernel/LazyBuiltinSlot";
import "./pageBuiltins";
import { islandLoader } from "./pageBuiltins";

const SIDE_DOCK_ACTION_ROOTS = new Set(["actions"]);
const sideDockActionsWatcher = createWatchedBuiltinLoader([islandLoader], () => SIDE_DOCK_ACTION_ROOTS);

export function ensureSideDockBuiltins(): Promise<void> {
  return sideDockActionsWatcher.ensure();
}
