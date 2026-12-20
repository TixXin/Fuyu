import { BUILTIN } from "@fuyu/plugin-base/client/slots";
import {
  createCatalogModuleLoader,
  createLazySlotComponent,
  createWatchedBuiltinLoader,
  ownerForFeatureRoot,
} from "../../../features/plugin-kernel/LazyBuiltinSlot";
import { builtinPlugins, builtinSwitchesSettled, cachedBuiltinSwitches } from "../../../features/plugin-kernel/builtinSwitches";
import { defineSlot } from "../../../features/plugin-kernel/slots";
import { RUNNER_REGS_BY_ROOT, runnerOwnersByRoot } from "./runnerManifest";

export const runnerModules = import.meta.glob(
  "../../../features/{agent-status,calendar,clipboard,file-shelf,media,messages,screenshot,timer,todos,translation}/plugin/runners.tsx",
);

export const runnerLoader = createCatalogModuleLoader(runnerModules, "runner", runnerOwnersByRoot());

type RunnerStubProps = Record<string, unknown>;

const runnerSlot = defineSlot<RunnerStubProps>("island.runner/v1");

const registeredRoots = new Set<string>();

export function registerBuiltinRunners(roots?: ReadonlySet<string>): void {
  for (const record of runnerLoader.records) {
    if (roots && !roots.has(record.root)) continue;
    if (registeredRoots.has(record.root)) continue;
    if (!(record.root in RUNNER_REGS_BY_ROOT)) continue;
    registeredRoots.add(record.root);
    const defaultOwner = ownerForFeatureRoot(record.root);
    const regs = RUNNER_REGS_BY_ROOT[record.root] ?? [{ id: `${record.root}.runner`, owner: defaultOwner }];
    for (const reg of regs) {
      const owner = reg.owner;
      const LazyRunner = createLazySlotComponent<RunnerStubProps>(
        owner,
        () =>
          owner === null
            ? runnerLoader.loadRoot(record.root, null, true)
            : runnerLoader.loadRoot(record.root, builtinPlugins(), builtinSwitchesSettled(), cachedBuiltinSwitches()),
        { isLoaded: () => runnerLoader.hasLoaded(record.root) },
      );
      runnerSlot.add({ id: reg.id, component: LazyRunner }, owner ?? BUILTIN);
    }
  }
}

const requestedRunnerRoots = new Set<string>();
const runnerWatcher = createWatchedBuiltinLoader([runnerLoader], () => requestedRunnerRoots);

export async function ensureFeatureRunners(roots: ReadonlySet<string>): Promise<void> {
  if (roots.size === 0) return;
  registerBuiltinRunners(roots);
  for (const root of roots) requestedRunnerRoots.add(root);
  await runnerWatcher.ensure();
}
