import { createCatalogModuleLoader, createWatchedBuiltinLoader } from "./features/plugin-kernel/LazyBuiltinSlot";
import { cachedBuiltinSwitches, shouldDeferBuiltinSwitchesSync } from "./features/plugin-kernel/builtinSwitches";
import { serviceFeaturesForWindow } from "./windowServicesMap";

const serviceModules = import.meta.glob("./features/*/plugin/services.ts");
const serviceLoader = createCatalogModuleLoader(serviceModules, "services");
const watchers = new Map<string, ReturnType<typeof createWatchedBuiltinLoader>>();

function usesBuiltinSwitchGating(kind: string | null): boolean {
  return kind === null || kind === "side" || kind === "desktop-widgets" || kind === "settings";
}

export async function loadWindowServicesFor(kind: string | null): Promise<void> {
  const features = serviceFeaturesForWindow(kind);
  if (features.length === 0) return;
  if (!usesBuiltinSwitchGating(kind)) {
    await Promise.all(
      features.map((feature) => {
        const load = serviceModules[`./features/${feature}/plugin/services.ts`];
        return load ? load() : Promise.resolve();
      }),
    );
    return;
  }
  const key = kind ?? "main";
  let watcher = watchers.get(key);
  if (!watcher) {
    const roots = new Set<string>(features);
    watcher = createWatchedBuiltinLoader([serviceLoader], () => roots);
    watchers.set(key, watcher);
  }
  const useCacheBeforeReady = shouldDeferBuiltinSwitchesSync(kind, cachedBuiltinSwitches());
  await watcher.ensure({ useCacheBeforeReady });
}
