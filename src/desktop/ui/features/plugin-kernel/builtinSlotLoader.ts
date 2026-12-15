import type { BuiltinPlugin } from "./api.ts";
import { isBuiltinEnabled } from "./builtinSwitches.ts";

export interface BuiltinCatalogEntry {
  readonly id: string;
  readonly root: string;
}

export type BuiltinModuleLoaderFn = () => Promise<unknown>;
export type BuiltinModuleMap = Readonly<Record<string, BuiltinModuleLoaderFn>>;

export interface BuiltinModuleRecord {
  readonly key: string;
  readonly root: string;
  readonly owner: string | null;
  readonly load: BuiltinModuleLoaderFn;
}

export interface BuiltinModuleLoader {
  readonly records: readonly BuiltinModuleRecord[];
  sync(plugins: readonly BuiltinPlugin[] | null, settled: boolean, roots?: ReadonlySet<string>): Promise<void>;
  loadRoot(root: string, plugins: readonly BuiltinPlugin[] | null, settled: boolean): Promise<boolean>;
  hasLoaded(root: string): boolean;
  loadedRoots(): ReadonlySet<string>;
}

const FEATURE_PLUGIN_PATH = /(?:^|\/)features\/([^/]+)\/plugin\//;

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
): boolean {
  if (owner === null) return true;
  if (plugins !== null) return isBuiltinEnabled(plugins, owner, true);
  return settled;
}

export function indexBuiltinModules(
  modules: BuiltinModuleMap,
  ownerByRoot: ReadonlyMap<string, string>,
): readonly BuiltinModuleRecord[] {
  const records: BuiltinModuleRecord[] = [];
  for (const [key, load] of Object.entries(modules)) {
    const root = rootOfPluginPath(key);
    if (!root) continue;
    records.push({ key, root, owner: ownerByRoot.get(root) ?? null, load });
  }
  return records;
}

export function createBuiltinModuleLoader(
  modules: BuiltinModuleMap,
  ownerByRoot: ReadonlyMap<string, string>,
  options?: { onError?: (root: string, error: unknown) => void },
): BuiltinModuleLoader {
  const records = indexBuiltinModules(modules, ownerByRoot);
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
    async sync(plugins, settled, roots) {
      const tasks: Promise<void>[] = [];
      for (const record of records) {
        if (roots && !roots.has(record.root)) continue;
        if (!shouldLoadBuiltinFeature(record.owner, plugins, settled)) continue;
        tasks.push(trigger(record));
      }
      if (tasks.length > 0) await Promise.all(tasks);
    },
    async loadRoot(root, plugins, settled) {
      const record = byRoot.get(root);
      if (!record) return false;
      if (!shouldLoadBuiltinFeature(record.owner, plugins, settled)) return false;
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

export const DESKTOP_WIDGET_RUNNER_ROOTS: Readonly<Record<string, readonly string[]>> = {
  todos: ["todos"],
  "next-meeting": ["calendar"],
  "month-calendar": ["calendar"],
  timer: ["timer"],
  stopwatch: ["timer"],
};

export const SIDE_DOCK_PAGE_RUNNER_ROOTS: Readonly<Record<string, readonly string[]>> = {
  todo: ["todos"],
  clipboard: ["clipboard"],
  shelf: ["file-shelf"],
  agents: ["agent-status"],
  music: ["media"],
  calendar: ["calendar"],
  timer: ["timer"],
  qq: ["messages"],
  screenshots: ["screenshot"],
  translation: ["translation"],
};

export function desktopRunnerRootsFor(widgetIds: readonly string[]): Set<string> {
  const roots = new Set<string>();
  for (const widgetId of widgetIds) {
    const list = DESKTOP_WIDGET_RUNNER_ROOTS[widgetId];
    if (!list) continue;
    for (const root of list) roots.add(root);
  }
  return roots;
}

export function sideDockRunnerRootsFor(pageIds: readonly string[], clipboardScreenshots: boolean): Set<string> {
  const roots = new Set<string>();
  for (const pageId of pageIds) {
    const list = SIDE_DOCK_PAGE_RUNNER_ROOTS[pageId];
    if (!list) continue;
    for (const root of list) roots.add(root);
    if (pageId === "clipboard" && clipboardScreenshots) roots.add("screenshot");
  }
  return roots;
}
