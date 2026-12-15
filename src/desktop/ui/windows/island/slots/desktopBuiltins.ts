import { desktopRunnerRootsFor } from "../../../features/plugin-kernel/builtinSlotLoader";
import { ensureFeatureRunners } from "./runnerBuiltins";
import { ensureWidgetsForIds } from "./widgetBuiltins";

export async function ensureDesktopBuiltins(widgetIds: readonly string[]): Promise<void> {
  if (widgetIds.length === 0) return;
  const runnerRoots = desktopRunnerRootsFor(widgetIds);
  await Promise.all([
    ensureWidgetsForIds(widgetIds),
    runnerRoots.size > 0 ? ensureFeatureRunners(runnerRoots) : Promise.resolve(),
  ]);
}
