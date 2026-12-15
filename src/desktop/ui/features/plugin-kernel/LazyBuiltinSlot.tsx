import { useEffect, useSyncExternalStore } from "react";
import { BUILTIN } from "@fuyu/plugin-base/client/slots";
import catalog from "../builtins.json";
import {
  builtinPlugins,
  builtinSwitchesSettled,
  subscribeBuiltinPlugins,
  subscribeBuiltinSwitchesReady,
  whenBuiltinSwitchesReady,
} from "./builtinSwitches";
import {
  createBuiltinModuleLoader,
  ownerMapFromCatalog,
  shouldLoadBuiltinFeature,
  type BuiltinModuleLoader,
  type BuiltinModuleMap,
} from "./builtinSlotLoader";
import { useBuiltinPlugins } from "./useBuiltinPlugins";

export const BUILTIN_OWNER_BY_ROOT: ReadonlyMap<string, string> = ownerMapFromCatalog(catalog.plugins);

export function ownerForFeatureRoot(root: string): string | null {
  return BUILTIN_OWNER_BY_ROOT.get(root) ?? null;
}

export function useBuiltinSwitchesSettled(): boolean {
  return useSyncExternalStore(
    subscribeBuiltinSwitchesReady,
    builtinSwitchesSettled,
    builtinSwitchesSettled,
  );
}

export function createCatalogModuleLoader(modules: BuiltinModuleMap, label: string): BuiltinModuleLoader {
  return createBuiltinModuleLoader(modules, BUILTIN_OWNER_BY_ROOT, {
    onError: (root, error) => console.error(`Failed to load ${label} module for ${root}`, error),
  });
}

export function createWatchedBuiltinLoader(
  loaders: readonly BuiltinModuleLoader[],
  roots?: () => ReadonlySet<string> | undefined,
): { ensure(): Promise<void>; refresh(): Promise<void> } {
  let watching = false;
  const syncNow = () => {
    const plugins = builtinPlugins();
    const settled = builtinSwitchesSettled();
    const filter = roots?.();
    return Promise.all(loaders.map((loader) => loader.sync(plugins, settled, filter))).then(() => undefined);
  };
  const startWatch = () => {
    if (watching) return;
    watching = true;
    subscribeBuiltinPlugins(() => {
      void syncNow();
    });
    subscribeBuiltinSwitchesReady(() => {
      void syncNow();
    });
  };
  return {
    async ensure() {
      startWatch();
      await syncNow();
      await whenBuiltinSwitchesReady();
      await syncNow();
    },
    refresh() {
      startWatch();
      return syncNow();
    },
  };
}

export function createLazySlotComponent<Props extends object>(
  owner: string | null,
  load: () => Promise<unknown>,
  shouldLoad?: (props: Props) => boolean,
): (props: Props) => null {
  const gatedOwner = owner === BUILTIN ? null : owner;
  let started = false;
  const kick = () => {
    if (started) return;
    started = true;
    void Promise.resolve()
      .then(() => load())
      .catch((error: unknown) => {
        started = false;
        console.error(`Failed to load lazy slot module${gatedOwner ? ` for ${gatedOwner}` : ""}`, error);
      });
  };
  return function LazyBuiltinSlot(props: Props) {
    const plugins = useBuiltinPlugins();
    const settled = useBuiltinSwitchesSettled();
    const allowed = shouldLoadBuiltinFeature(gatedOwner, plugins, settled) && (shouldLoad ? shouldLoad(props) : true);
    useEffect(() => {
      if (allowed) kick();
    }, [allowed]);
    return null;
  };
}
