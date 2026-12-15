import type { BuiltinPlugin } from "./api.ts";
import { isBuiltinEnabled } from "./builtinSwitches.ts";

export interface BuiltinCatalogEntry {
  readonly id: string;
  readonly root: string;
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
  sync(
    plugins: readonly BuiltinPlugin[] | null,
    settled: boolean,
    roots?: ReadonlySet<string>,
    cachedSwitches?: BuiltinSwitchCache | null,
  ): Promise<void>;
  loadRoot(
    root: string,
    plugins: readonly BuiltinPlugin[] | null,
    settled: boolean,
    cachedSwitches?: BuiltinSwitchCache | null,
  ): Promise<boolean>;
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
  return new Map(plugins.map((plugin) => [plugin.root, plugin.id]));
}

export function shouldLoadBuiltinFeature(
  owner: string | null,
  plugins: readonly BuiltinPlugin[] | null,
  settled: boolean,
  cachedSwitches?: BuiltinSwitchCache | null,
): boolean {
  if (owner === null) return true;
  if (plugins !== null) return isBuiltinEnabled(plugins, owner, true);
  if (settled) return true;
  if (cachedSwitches) return cachedSwitches[owner] !== false;
  return false;
}

export function shouldLoadBuiltinModule(
  owners: readonly (string | null)[],
  plugins: readonly BuiltinPlugin[] | null,
  settled: boolean,
  cachedSwitches?: BuiltinSwitchCache | null,
): boolean {
  if (owners.length === 0) return true;
  return owners.some((owner) => shouldLoadBuiltinFeature(owner, plugins, settled, cachedSwitches));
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
      const tasks: Promise<void>[] = [];
      for (const record of records) {
        if (roots && !roots.has(record.root)) continue;
        if (!shouldLoadBuiltinModule(record.owners, plugins, settled, cachedSwitches)) continue;
        tasks.push(trigger(record));
      }
      if (tasks.length > 0) await Promise.all(tasks);
    },
    async loadRoot(root, plugins, settled, cachedSwitches) {
      const record = byRoot.get(root);
      if (!record) return false;
      if (!shouldLoadBuiltinModule(record.owners, plugins, settled, cachedSwitches)) return false;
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
