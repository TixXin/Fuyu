import { useEffect, useSyncExternalStore } from "react";
import { BUILTIN } from "@fuyu/plugin-base/client/slots";
import catalog from "../builtins.json";
import {
  builtinPlugins,
  builtinSwitchesSettled,
  cachedBuiltinSwitches,
  subscribeBuiltinPlugins,
  subscribeBuiltinSwitchesReady,
  whenBuiltinSwitchesReady,
} from "./builtinSwitches";
import {
  createBuiltinModuleLoader,
  createLazyRetryController,
  ownerMapFromCatalog,
  shouldLoadBuiltinFeature,
  type BuiltinModuleLoader,
  type BuiltinModuleMap,
  type BuiltinSwitchCache,
} from "./builtinSlotLoader";
import { useBuiltinPlugins } from "./useBuiltinPlugins";

const DEFAULT_RETRY_DELAYS_MS: readonly number[] = [1_000, 3_000];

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

export function createCatalogModuleLoader(
  modules: BuiltinModuleMap,
  label: string,
  ownersByRoot?: ReadonlyMap<string, readonly (string | null)[]>,
): BuiltinModuleLoader {
  return createBuiltinModuleLoader(modules, BUILTIN_OWNER_BY_ROOT, {
    ownersByRoot,
    onError: (root, error) => console.error(`Failed to load ${label} module for ${root}`, error),
  });
}

export function createWatchedBuiltinLoader(
  loaders: readonly BuiltinModuleLoader[],
  roots?: () => ReadonlySet<string> | undefined,
): {
  ensure(options?: { useCacheBeforeReady?: boolean }): Promise<void>;
  refresh(cached?: BuiltinSwitchCache | null): Promise<void>;
} {
  let watching = false;
  const syncNow = (cached?: BuiltinSwitchCache | null) => {
    const plugins = builtinPlugins();
    const settled = builtinSwitchesSettled();
    const filter = roots?.();
    return Promise.all(loaders.map((loader) => loader.sync(plugins, settled, filter, cached))).then(() => undefined);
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
    async ensure(options) {
      startWatch();
      if (options?.useCacheBeforeReady && builtinPlugins() === null && !builtinSwitchesSettled()) {
        const cached = cachedBuiltinSwitches();
        if (cached) {
          void whenBuiltinSwitchesReady();
          await syncNow(cached);
          return;
        }
      }
      await syncNow();
      await whenBuiltinSwitchesReady();
      await syncNow();
    },
    refresh(cached) {
      startWatch();
      return syncNow(cached);
    },
  };
}

export interface LazySlotOptions<Props extends object> {
  readonly shouldLoad?: (props: Props) => boolean;
  readonly isLoaded?: () => boolean;
  readonly retryDelaysMs?: readonly number[];
}

export function createLazySlotComponent<Props extends object>(
  owner: string | null,
  load: () => Promise<boolean | void>,
  options?: LazySlotOptions<Props>,
): (props: Props) => null {
  const gatedOwner = owner === BUILTIN ? null : owner;
  const retryDelays = options?.retryDelaysMs ?? DEFAULT_RETRY_DELAYS_MS;
  const controller = createLazyRetryController(load, {
    isLoaded: options?.isLoaded,
    onError: (error) => {
      console.error(`Failed to load lazy slot module${gatedOwner ? ` for ${gatedOwner}` : ""}`, error);
    },
  });

  return function LazyBuiltinSlot(props: Props) {
    const plugins = useBuiltinPlugins();
    const settled = useBuiltinSwitchesSettled();
    const allowed =
      shouldLoadBuiltinFeature(gatedOwner, plugins, settled) &&
      (options?.shouldLoad ? options.shouldLoad(props) : true);

    useEffect(() => {
      if (!allowed) return;
      let cancelled = false;
      let retryTimer: ReturnType<typeof setTimeout> | null = null;
      let attemptIndex = 0;

      const clearRetry = () => {
        if (retryTimer !== null) {
          clearTimeout(retryTimer);
          retryTimer = null;
        }
      };

      const run = () => {
        if (cancelled || options?.isLoaded?.()) return;
        clearRetry();
        void controller.attempt().then((ok) => {
          if (cancelled || ok) return;
          const delay = retryDelays[attemptIndex];
          if (delay === undefined) return;
          attemptIndex += 1;
          retryTimer = setTimeout(run, delay);
        });
      };

      const onWake = () => {
        attemptIndex = 0;
        run();
      };

      run();
      if (typeof window !== "undefined") {
        window.addEventListener("focus", onWake);
        window.addEventListener("online", onWake);
      }
      return () => {
        cancelled = true;
        clearRetry();
        if (typeof window !== "undefined") {
          window.removeEventListener("focus", onWake);
          window.removeEventListener("online", onWake);
        }
      };
    }, [allowed]);

    return null;
  };
}
