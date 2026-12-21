import type { BuiltinPlugin } from "./api.ts";

export const DEFAULT_BUILTIN_RETRY_DELAYS_MS: readonly number[] = [1_000, 3_000];

export interface BuiltinCatalogEntry {
  readonly id: string;
  readonly root: string;
  readonly defaultOff?: boolean;
}

export type BuiltinModuleLoaderFn = () => Promise<unknown>;
export type BuiltinModuleMap = Readonly<Record<string, BuiltinModuleLoaderFn>>;
export type BuiltinSwitchCache = Readonly<Record<string, boolean>>;

export interface BuiltinModuleRecord {
  readonly key: string;
  readonly root: string;
  readonly owners: readonly (string | null)[];
  readonly load: BuiltinModuleLoaderFn;
}

export interface BuiltinModuleLoader {
  readonly records: readonly BuiltinModuleRecord[];
  sync(plugins: readonly BuiltinPlugin[] | null, settled: boolean, roots?: ReadonlySet<string>, cachedSwitches?: BuiltinSwitchCache | null): Promise<boolean>;
  loadRoot(root: string, plugins: readonly BuiltinPlugin[] | null, settled: boolean, cachedSwitches?: BuiltinSwitchCache | null): Promise<boolean>;
  hasLoaded(root: string): boolean;
  loadedRoots(): ReadonlySet<string>;
}

const FEATURE_PLUGIN_PATH = /(?:^|\/)features\/([^/]+)\/plugin\//;

const compareStrings = (a: string, b: string) => (a < b ? -1 : a > b ? 1 : 0);

export function rootOfPluginPath(path: string): string | null {
  const match = FEATURE_PLUGIN_PATH.exec(path.replace(/\\/g, "/"));
  return match ? match[1] : null;
}

export function ownerMapFromCatalog(plugins: readonly BuiltinCatalogEntry[]): ReadonlyMap<string, string> {
  return new Map(plugins.filter((plugin) => plugin.root !== "plugin-kernel").map((plugin) => [plugin.root, plugin.id]));
}

export function defaultOffSetFromCatalog(plugins: readonly BuiltinCatalogEntry[]): ReadonlySet<string> {
  return new Set(plugins.filter((plugin) => plugin.defaultOff === true).map((plugin) => plugin.id));
}

export function shouldLoadBuiltinFeature(
  owner: string | null,
  plugins: readonly BuiltinPlugin[] | null,
  settled: boolean,
  cachedSwitches?: BuiltinSwitchCache | null,
  defaultOffIds?: ReadonlySet<string>,
): boolean {
  if (owner === null) return true;
  const enabledByDefault = !(defaultOffIds?.has(owner) ?? false);
  if (plugins !== null) return plugins.find((plugin) => plugin.id === owner)?.enabled ?? enabledByDefault;
  if (cachedSwitches) return cachedSwitches[owner] ?? enabledByDefault;
  return settled;
}

export function shouldLoadBuiltinModule(
  owners: readonly (string | null)[],
  plugins: readonly BuiltinPlugin[] | null,
  settled: boolean,
  cachedSwitches?: BuiltinSwitchCache | null,
  defaultOffIds?: ReadonlySet<string>,
): boolean {
  if (owners.length === 0) return true;
  return owners.some((owner) => shouldLoadBuiltinFeature(owner, plugins, settled, cachedSwitches, defaultOffIds));
}

export function indexBuiltinModules(
  modules: BuiltinModuleMap,
  ownerByRoot: ReadonlyMap<string, string>,
  ownersByRoot?: ReadonlyMap<string, readonly (string | null)[]>,
): readonly BuiltinModuleRecord[] {
  const records: BuiltinModuleRecord[] = [];
  for (const [key, load] of Object.entries(modules)) {
    const root = rootOfPluginPath(key);
    if (!root) continue;
    const explicit = ownersByRoot?.get(root);
    const owners = explicit && explicit.length > 0 ? explicit : [ownerByRoot.get(root) ?? null];
    records.push({ key, root, owners, load });
  }
  records.sort((a, b) => compareStrings(a.root, b.root));
  return records;
}

export function createBuiltinModuleLoader(
  modules: BuiltinModuleMap,
  ownerByRoot: ReadonlyMap<string, string>,
  options?: {
    ownersByRoot?: ReadonlyMap<string, readonly (string | null)[]>;
    defaultOffIds?: ReadonlySet<string>;
    onError?: (root: string, error: unknown) => void;
  },
): BuiltinModuleLoader {
  const records = indexBuiltinModules(modules, ownerByRoot, options?.ownersByRoot);
  const byRoot = new Map<string, BuiltinModuleRecord>();
  for (const record of records) byRoot.set(record.root, record);
  const loaded = new Set<string>();
  const inFlight = new Map<string, Promise<void>>();

  const trigger = (record: BuiltinModuleRecord): Promise<void> => {
    if (loaded.has(record.root)) return Promise.resolve();
    const existing = inFlight.get(record.root);
    if (existing) return existing;
    const task = Promise.resolve()
      .then(() => record.load())
      .then(() => {
        loaded.add(record.root);
      })
      .catch((error: unknown) => {
        options?.onError?.(record.root, error);
      })
      .finally(() => {
        inFlight.delete(record.root);
      });
    inFlight.set(record.root, task);
    return task;
  };

  return {
    records,
    async sync(plugins, settled, roots, cachedSwitches) {
      const wanted: BuiltinModuleRecord[] = [];
      for (const record of records) {
        if (roots && !roots.has(record.root)) continue;
        if (!shouldLoadBuiltinModule(record.owners, plugins, settled, cachedSwitches, options?.defaultOffIds)) continue;
        wanted.push(record);
      }
      if (wanted.length > 0) await Promise.all(wanted.map((record) => trigger(record)));
      return wanted.every((record) => loaded.has(record.root));
    },
    async loadRoot(root, plugins, settled, cachedSwitches) {
      const record = byRoot.get(root);
      if (!record) return false;
      if (!shouldLoadBuiltinModule(record.owners, plugins, settled, cachedSwitches, options?.defaultOffIds)) return false;
      await trigger(record);
      return loaded.has(root);
    },
    hasLoaded(root) {
      return loaded.has(root);
    },
    loadedRoots() {
      return new Set(loaded);
    },
  };
}

export interface LazyRetryController {
  attempt(): Promise<boolean>;
  inFlight(): boolean;
  failures(): number;
  reset(): void;
}

export function createLazyRetryController(
  load: () => Promise<boolean | void>,
  options?: {
    isLoaded?: () => boolean;
    onError?: (error: unknown) => void;
  },
): LazyRetryController {
  let pending: Promise<boolean> | null = null;
  let failureCount = 0;

  return {
    attempt() {
      if (options?.isLoaded?.()) return Promise.resolve(true);
      if (pending) return pending;
      const run = Promise.resolve()
        .then(() => load())
        .then((result) => {
          const ok = result !== false;
          if (ok) failureCount = 0;
          else failureCount += 1;
          return ok;
        })
        .catch((error: unknown) => {
          failureCount += 1;
          options?.onError?.(error);
          return false;
        })
        .finally(() => {
          pending = null;
        });
      pending = run;
      return run;
    },
    inFlight() {
      return pending !== null;
    },
    failures() {
      return failureCount;
    },
    reset() {
      failureCount = 0;
    },
  };
}

export function waitWithTimeout<T>(
  promise: Promise<T>,
  timeoutMs: number,
  fallback: T,
): Promise<{ value: T; timedOut: boolean }> {
  if (!Number.isFinite(timeoutMs) || timeoutMs < 0) {
    return promise.then((value) => ({ value, timedOut: false }));
  }
  return new Promise((resolve) => {
    let done = false;
    const timer = setTimeout(() => {
      if (done) return;
      done = true;
      resolve({ value: fallback, timedOut: true });
    }, timeoutMs);
    void promise.then(
      (value) => {
        if (done) return;
        done = true;
        clearTimeout(timer);
        resolve({ value, timedOut: false });
      },
      () => {
        if (done) return;
        done = true;
        clearTimeout(timer);
        resolve({ value: fallback, timedOut: false });
      },
    );
  });
}

export interface BuiltinSwitchesSource {
  builtinPlugins(): readonly BuiltinPlugin[] | null;
  builtinSwitchesSettled(): boolean;
  cachedBuiltinSwitches(): BuiltinSwitchCache | null;
  subscribeBuiltinPlugins(listener: (plugins: readonly BuiltinPlugin[] | null) => void): () => void;
  subscribeBuiltinSwitchesReady(listener: () => void): () => void;
  whenBuiltinSwitchesReady(): Promise<readonly BuiltinPlugin[] | null>;
}

export interface WatchedBuiltinLoaderOptions {
  roots?: () => ReadonlySet<string> | undefined;
  retryDelaysMs?: readonly number[];
  addWakeListener?: (handler: () => void) => () => void;
  setTimer?: (handler: () => void, delayMs: number) => () => void;
}

export interface WatchedBuiltinLoader {
  ensure(): Promise<void>;
  refresh(cached?: BuiltinSwitchCache | null): Promise<void>;
  whenIdle(): Promise<void>;
  dispose(): void;
}

function defaultSetTimer(handler: () => void, delayMs: number): () => void {
  const handle = setTimeout(handler, delayMs);
  return () => clearTimeout(handle);
}

function defaultWakeListener(handler: () => void): () => void {
  if (typeof window === "undefined") return () => undefined;
  window.addEventListener("focus", handler);
  window.addEventListener("online", handler);
  return () => {
    window.removeEventListener("focus", handler);
    window.removeEventListener("online", handler);
  };
}

export function createWatchedBuiltinLoaderWith(
  loaders: readonly BuiltinModuleLoader[],
  switches: BuiltinSwitchesSource,
  options?: WatchedBuiltinLoaderOptions,
): WatchedBuiltinLoader {
  const retryDelays = options?.retryDelaysMs ?? DEFAULT_BUILTIN_RETRY_DELAYS_MS;
  const addWakeListener = options?.addWakeListener ?? defaultWakeListener;
  const setTimer = options?.setTimer ?? defaultSetTimer;
  let watching = false;
  let disposed = false;
  let hasFailed = false;
  let attemptIndex = 0;
  let cancelRetryTimer: (() => void) | null = null;
  const activeSyncs = new Set<Promise<void>>();
  const unsubscribers: Array<() => void> = [];

  const clearRetry = () => {
    if (cancelRetryTimer !== null) { cancelRetryTimer(); cancelRetryTimer = null; }
  };

  const trackSync = (promise: Promise<void>): Promise<void> => {
    activeSyncs.add(promise);
    return promise.finally(() => { activeSyncs.delete(promise); });
  };

  const syncNow = async (cachedOverride?: BuiltinSwitchCache | null): Promise<void> => {
    if (disposed) return;
    const plugins = switches.builtinPlugins();
    const settled = switches.builtinSwitchesSettled();
    const cached =
      plugins === null ? (cachedOverride !== undefined ? cachedOverride : switches.cachedBuiltinSwitches()) : null;
    const filter = options?.roots?.();
    const outcomes = await Promise.all(loaders.map((loader) => loader.sync(plugins, settled, filter, cached)));
    if (disposed) return;
    if (outcomes.every(Boolean)) {
      hasFailed = false;
      attemptIndex = 0;
      clearRetry();
      return;
    }
    hasFailed = true;
    if (cancelRetryTimer === null) {
      const delay = retryDelays[attemptIndex];
      if (delay !== undefined) {
        attemptIndex += 1;
        cancelRetryTimer = setTimer(() => {
          cancelRetryTimer = null;
          void trackSync(syncNow());
        }, delay);
      }
    }
  };

  const startWatch = () => {
    if (watching || disposed) return;
    watching = true;
    let subscribing = true;
    unsubscribers.push(
      switches.subscribeBuiltinPlugins(() => {
        if (subscribing) return;
        clearRetry();
        attemptIndex = 0;
        void trackSync(syncNow());
      }),
    );
    subscribing = false;
    unsubscribers.push(
      switches.subscribeBuiltinSwitchesReady(() => {
        if (switches.builtinPlugins() !== null) return;
        void trackSync(syncNow());
      }),
    );
    unsubscribers.push(
      addWakeListener(() => {
        if (disposed || !hasFailed) return;
        clearRetry();
        attemptIndex = 0;
        void trackSync(syncNow());
      }),
    );
  };

  return {
    async ensure() {
      startWatch();
      if (switches.builtinSwitchesSettled()) {
        await trackSync(syncNow());
        return;
      }
      if (switches.builtinPlugins() === null) {
        const cached = switches.cachedBuiltinSwitches();
        if (cached) {
          void switches.whenBuiltinSwitchesReady();
          await trackSync(syncNow(cached));
          return;
        }
      }
      await trackSync(syncNow());
      await switches.whenBuiltinSwitchesReady();
      await trackSync(syncNow());
    },
    refresh(cached) {
      startWatch();
      return trackSync(syncNow(cached));
    },
    async whenIdle() {
      while (activeSyncs.size > 0) {
        await Promise.all([...activeSyncs]);
      }
    },
    dispose() {
      disposed = true;
      clearRetry();
      for (const unsub of unsubscribers.splice(0)) unsub();
    },
  };
}
