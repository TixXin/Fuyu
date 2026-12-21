import { registerBackupSwitches, type BuiltinSwitchSnapshot } from "../../lib/settings-backup/storage.ts";
import catalog from "../builtins.json" with { type: "json" };
import { getBuiltinPlugins, onBuiltinPluginsChanged, setBuiltinPluginConfig, setBuiltinPluginEnabled, type BuiltinConfigValue, type BuiltinPlugin } from "./api.ts";
import { defaultOffSetFromCatalog, waitWithTimeout } from "./builtinSlotLoader.ts";
import { loadCachedBuiltinSwitches, loadMigratedSwitches, saveCachedBuiltinSwitches, saveMigratedSwitches } from "./storage.ts";

type Listener = (plugins: readonly BuiltinPlugin[] | null) => void;
type ReadyListener = () => void;

export const BUILTIN_SWITCHES_TIMEOUT_MS = 1_500;

let current: readonly BuiltinPlugin[] | null = null;
let listening = false;
let loading = false;
let settled = false;
let version = 0;
const listeners = new Set<Listener>();
const readyListeners = new Set<ReadyListener>();
let readyWaiters: Array<(plugins: readonly BuiltinPlugin[] | null) => void> = [];

function hasTauriBridge(): boolean {
  if (typeof window === "undefined") return false;
  const internals = (window as unknown as { __TAURI_INTERNALS__?: { invoke?: unknown } }).__TAURI_INTERNALS__;
  return typeof internals?.invoke === "function";
}

function markSettled() {
  if (settled) return;
  settled = true;
  const waiters = readyWaiters;
  readyWaiters = [];
  for (const resolve of waiters) resolve(current);
  for (const listener of readyListeners) listener();
}

export function normalizeBuiltinPlugins(value: unknown): BuiltinPlugin[] | null {
  if (!Array.isArray(value)) return null;
  const plugins: BuiltinPlugin[] = [];
  for (const item of value as unknown[]) {
    if (typeof item !== "object" || item === null) continue;
    const { id, kind, enabled, supersededBy, retired, background, config } = item as Record<string, unknown>;
    if (typeof id !== "string" || typeof enabled !== "boolean") continue;
    plugins.push({
      id,
      kind: kind === "essential" ? "essential" : "builtin",
      enabled,
      ...(typeof supersededBy === "string" && supersededBy ? { supersededBy } : {}),
      ...(retired === true ? { retired: true } : {}),
      background: Array.isArray(background)
        ? background.flatMap((entry: unknown) => {
            const { name, registered, running } = (entry ?? {}) as Record<string, unknown>;
            return typeof name === "string" ? [{ name, registered: registered === true, running: running === true }] : [];
          })
        : [],
      config: typeof config === "object" && config !== null && !Array.isArray(config) ? { ...(config as Record<string, unknown>) } : {},
    });
  }
  return plugins;
}

function publish(value: unknown) {
  const next = normalizeBuiltinPlugins(value);
  if (!next) return;
  version += 1;
  current = next;
  saveCachedBuiltinSwitches(next);
  markSettled();
  for (const listener of listeners) listener(next);
}

export function disabledBuiltinIds(plugins: readonly BuiltinPlugin[] | null): string[] {
  return (plugins ?? []).filter((plugin) => !plugin.enabled).map((plugin) => plugin.id);
}

export function isBuiltinEnabled(plugins: readonly BuiltinPlugin[] | null, id: string, fallback = true): boolean {
  if (!plugins) return fallback;
  return plugins.find((plugin) => plugin.id === id)?.enabled ?? fallback;
}

export function isBuiltinRetired(plugins: readonly BuiltinPlugin[] | null, id: string): boolean {
  if (!plugins) return false;
  const found = plugins.find((plugin) => plugin.id === id);
  if (!found) return true;
  return found.retired === true;
}

export function builtinConfigBoolean(plugins: readonly BuiltinPlugin[] | null, id: string, key: string): boolean | undefined {
  const value = plugins?.find((plugin) => plugin.id === id)?.config[key];
  return typeof value === "boolean" ? value : undefined;
}

const DEFAULT_OFF_BUILTIN_IDS = defaultOffSetFromCatalog(catalog.plugins);

export function cachedBuiltinSwitches(): Readonly<Record<string, boolean>> | null {
  return loadCachedBuiltinSwitches();
}

export function cachedDisabledBuiltinIds(
  cached: Readonly<Record<string, boolean>> | null = cachedBuiltinSwitches(),
  defaultOffIds: ReadonlySet<string> = DEFAULT_OFF_BUILTIN_IDS,
): string[] {
  if (!cached) return [];
  const disabled = new Set<string>();
  for (const [id, enabled] of Object.entries(cached)) {
    if (enabled === false) disabled.add(id);
  }
  for (const id of defaultOffIds) {
    if (cached[id] !== true) disabled.add(id);
  }
  return [...disabled];
}

export function startBuiltinSwitches() {
  if (!hasTauriBridge()) {
    markSettled();
    return;
  }
  if (!listening) {
    listening = true;
    void Promise.resolve()
      .then(() => onBuiltinPluginsChanged(publish))
      .catch(() => {
        listening = false;
      });
  }
  if (!current && !loading) {
    loading = true;
    const asked = version;
    void Promise.resolve()
      .then(() => getBuiltinPlugins())
      .then((plugins) => {
        if (version === asked) publish(plugins);
        markSettled();
      })
      .catch(() => {
        markSettled();
      })
      .finally(() => {
        loading = false;
      });
  }
}

export function builtinPlugins(): readonly BuiltinPlugin[] | null {
  return current;
}

export function builtinSwitchesSettled(): boolean {
  return settled;
}

export function subscribeBuiltinSwitchesReady(listener: ReadyListener): () => void {
  startBuiltinSwitches();
  readyListeners.add(listener);
  return () => {
    readyListeners.delete(listener);
  };
}

export async function whenBuiltinSwitchesReady(
  timeoutMs = BUILTIN_SWITCHES_TIMEOUT_MS,
): Promise<readonly BuiltinPlugin[] | null> {
  startBuiltinSwitches();
  if (settled) return current;
  const pending = new Promise<readonly BuiltinPlugin[] | null>((resolve) => {
    readyWaiters.push(resolve);
  });
  const { value, timedOut } = await waitWithTimeout(pending, timeoutMs, null);
  if (timedOut) markSettled();
  return value;
}

export function subscribeBuiltinPlugins(listener: Listener): () => void {
  startBuiltinSwitches();
  listeners.add(listener);
  if (current) listener(current);
  return () => {
    listeners.delete(listener);
  };
}

export async function switchBuiltinPlugin(id: string, enabled: boolean): Promise<void> {
  publish(await setBuiltinPluginEnabled(id, enabled));
}

export async function setBuiltinConfig(id: string, key: string, value: BuiltinConfigValue | null): Promise<void> {
  publish(await setBuiltinPluginConfig(id, key, value));
}

function snapshotForBackup(): BuiltinSwitchSnapshot | null {
  if (!current) return null;
  return {
    enabled: Object.fromEntries(current.map((plugin) => [plugin.id, plugin.enabled])),
    config: Object.fromEntries(current.map((plugin) => [plugin.id, plugin.config])),
  };
}

registerBackupSwitches({
  snapshot: snapshotForBackup,
  apply(restored) {
    if (restored.migrated.length > 0) {
      saveMigratedSwitches([...loadMigratedSwitches(), ...restored.migrated]);
    }
    for (const [id, enabled] of restored.plugins) {
      if (current?.find((plugin) => plugin.id === id)?.enabled === enabled) continue;
      void switchBuiltinPlugin(id, enabled).catch((error: unknown) => {
        console.error(`Could not restore the built-in plugin ${id}`, error);
      });
    }
    for (const [id, key, value] of restored.configs) {
      if (current?.find((plugin) => plugin.id === id)?.config[key] === value) continue;
      void setBuiltinConfig(id, key, value).catch((error: unknown) => {
        console.error(`Could not restore ${id}.${key}`, error);
      });
    }
  },
});
