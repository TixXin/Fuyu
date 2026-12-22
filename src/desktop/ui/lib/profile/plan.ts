import { addressEntries, declaredLocalKeys, isBlank, listedKeys, takeLocal, type AddressEntry, type PluginSettings } from "../../utils/pluginConfigKeys.mjs";
import { planConfig } from "../../utils/pluginConfigMerge.mjs";

export type ProfileScalar = string | number | boolean;

export type ProfilePlugin = {
  id: string;
  source: "market" | "manual";
  enabled: boolean;
  version?: string;
  config?: Record<string, unknown>;
  configOmitted?: "tooLarge";
  configLocal?: string[];
  storage?: Record<string, unknown>;
};

export type ProfileBuiltin = { enabled: boolean; config?: Record<string, ProfileScalar> };

export type FuyuProfile = {
  format: "fuyu-profile";
  version: number;
  exportedAt: string;
  from: { app: string; platform: string };
  plugins: ProfilePlugin[];
  builtins: Record<string, ProfileBuiltin>;
  settings: Record<string, unknown>;
  shortcuts?: { plugins: Record<string, Record<string, string | null>> };
  machineSpecific: string[];
  signature?: unknown;
};

export type LocalPlugin = { id: string; enabled: boolean };
export type LocalBuiltin = { id: string; enabled: boolean; config: Readonly<Record<string, unknown>> };

export type LocalPluginConfig = { values: PluginSettings; schema?: unknown; hasSecrets?: boolean };

export type LocalState = {
  platform: string;
  readSetting: (key: string) => string | null;
  isSettingKey: (key: string) => boolean;
  installed: readonly LocalPlugin[];
  builtins: readonly LocalBuiltin[] | null;
  latestVersion?: (id: string) => string | null;
  pluginConfigs?: Readonly<Record<string, LocalPluginConfig | undefined>>;
};

export type AddressChange = { id: string; key: string; value: string; current: string | null; held: boolean };
export type SetAgain = { id: string; keys: string[] };

export type SettingChange = { key: string; fields: string[] };
export type BuiltinChange = { id: string; enabled: boolean | null; config: [string, ProfileScalar][] };
export type ShortcutChange = { plugin: string; command: string; keybinding: string | null };

export type ProfilePlan = {
  install: ProfilePlugin[];
  manual: ProfilePlugin[];
  newerMajor: string[];
  switches: LocalPlugin[];
  configs: ProfilePlugin[];
  addresses: AddressChange[];
  setAgain: SetAgain[];
  builtins: BuiltinChange[];
  settings: SettingChange[];
  writes: Record<string, string>;
  shortcuts: ShortcutChange[];
  skipped: { shortcuts: number; storage: string[]; signature: boolean };
};

const SHORTCUT_FIELD = /shortcut|modifiers$/i;

const same = (a: unknown, b: unknown) => JSON.stringify(a) === JSON.stringify(b);

function isRecord(value: unknown): value is Record<string, unknown> {
  return typeof value === "object" && value !== null && !Array.isArray(value);
}

function parseRecord(raw: string | null): Record<string, unknown> | null {
  if (raw === null) return null;
  try {
    const value: unknown = JSON.parse(raw);
    return isRecord(value) ? value : null;
  } catch {
    return null;
  }
}

function majorOf(version: string): number | null {
  const match = /^[\^~]?(\d+)\./.exec(version);
  return match ? Number(match[1]) : null;
}

export function crossesPlatform(profile: FuyuProfile, platform: string): boolean {
  return profile.from.platform !== "" && profile.from.platform !== platform;
}

function planSetting(key: string, incoming: unknown, current: string | null, skipShortcuts: boolean, skipped: { count: number }): { write: string; fields: string[] } | null {
  if (isRecord(incoming)) {
    const base = parseRecord(current) ?? {};
    const merged: Record<string, unknown> = { ...base };
    const fields: string[] = [];
    for (const [field, value] of Object.entries(incoming)) {
      if (skipShortcuts && SHORTCUT_FIELD.test(field)) {
        if (!same(base[field], value)) skipped.count += 1;
        continue;
      }
      if (same(base[field], value)) continue;
      merged[field] = value;
      fields.push(field);
    }
    return fields.length > 0 ? { write: JSON.stringify(merged), fields } : null;
  }
  if (skipShortcuts && SHORTCUT_FIELD.test(key)) {
    skipped.count += 1;
    return null;
  }
  const write = typeof incoming === "string" ? incoming : JSON.stringify(incoming);
  return write === current ? null : { write, fields: [] };
}

const owns = (object: object, key: string) => Object.prototype.hasOwnProperty.call(object, key);

function valueAt(config: Record<string, unknown>, name: string): unknown {
  if (owns(config, name)) return config[name];
  return name.split(".").reduce<unknown>((value, part) => (isRecord(value) && owns(value, part) ? value[part] : undefined), config);
}

function addressChanges(field: string, before: unknown, after: unknown, held: boolean): (AddressEntry & { current: string | null })[] {
  const mine = addressEntries({ [field]: before });
  const next = addressEntries({ [field]: after });
  const has = (list: readonly AddressEntry[], entry: AddressEntry) => list.some((other) => other.key === entry.key && other.value === entry.value);
  const replaced = (at: string) => mine.find((entry) => entry.at === at && !has(next, entry))?.value ?? null;
  const added = next.filter((entry) => !has(mine, entry)).map(({ key, at, value }) => ({ key, value, current: replaced(at) }));
  const cleared = mine
    .filter((entry) => !next.some((other) => other.key === entry.key))
    .map(({ key, value }) => {
      const raw = valueAt({ [field]: after }, key);
      return { key, value: typeof raw === "string" || typeof raw === "number" ? String(raw) : "", current: value };
    });
  if (added.length + cleared.length > 0 || !held) return [...added, ...cleared];
  const valueThere = (list: typeof mine, at: string) => list.find((entry) => entry.at === at)?.value;
  const moved = next.filter((entry) => valueThere(mine, entry.at) !== entry.value).map(({ key, at, value }) => ({ key, value, current: valueThere(mine, at) ?? null }));
  const left = mine.filter((entry) => valueThere(next, entry.at) === undefined).map(({ key, value }) => ({ key, value: "", current: value }));
  return [...moved, ...left];
}

function planPluginConfig(plugin: ProfilePlugin, here: LocalPluginConfig | undefined, plan: ProfilePlan) {
  if (plugin.source !== "market") return;
  const current = here?.values ?? {};
  const wanted = plugin.config ?? {};
  const { local } = takeLocal(wanted, declaredLocalKeys(here?.schema));
  const agreed = planConfig(wanted, here, true);
  const { held } = planConfig(wanted, here);
  const keys = [...listedKeys(plugin.configLocal, local).filter((key) => isBlank(valueAt(current, key))), ...agreed.kept];
  if (keys.length > 0) plan.setAgain.push({ id: plugin.id, keys });
  for (const [field, value] of Object.entries(agreed.values)) {
    const waits = held.includes(field);
    for (const address of addressChanges(field, current[field], value, waits)) plan.addresses.push({ id: plugin.id, ...address, held: waits });
  }
}

export function planProfile(profile: FuyuProfile, local: LocalState): ProfilePlan {
  const skipShortcuts = crossesPlatform(profile, local.platform);
  const skippedShortcuts = { count: 0 };
  const plan: ProfilePlan = {
    install: [],
    manual: [],
    newerMajor: [],
    switches: [],
    configs: [],
    addresses: [],
    setAgain: [],
    builtins: [],
    settings: [],
    writes: {},
    shortcuts: [],
    skipped: { shortcuts: 0, storage: [], signature: profile.signature !== undefined },
  };
  for (const plugin of profile.plugins) {
    planPluginConfig(plugin, local.pluginConfigs?.[plugin.id], plan);
    if (plugin.storage) plan.skipped.storage.push(plugin.id);
    const installed = local.installed.find((item) => item.id === plugin.id);
    if (!installed) {
      if (plugin.source === "manual") plan.manual.push(plugin);
      else plan.install.push(plugin);
      const latest = local.latestVersion?.(plugin.id) ?? null;
      const wanted = plugin.version ? majorOf(plugin.version) : null;
      const offered = latest ? majorOf(latest) : null;
      if (plugin.source === "market" && wanted !== null && offered !== null && offered > wanted) plan.newerMajor.push(plugin.id);
      continue;
    }
    if (installed.enabled !== plugin.enabled) plan.switches.push({ id: plugin.id, enabled: plugin.enabled });
    if (plugin.config && Object.keys(plugin.config).length > 0) plan.configs.push(plugin);
  }
  for (const [id, wanted] of Object.entries(profile.builtins)) {
    const current = local.builtins?.find((item) => item.id === id);
    if (!current) continue;
    const config = Object.entries(wanted.config ?? {}).filter(([key, value]) => {
      if (skipShortcuts && SHORTCUT_FIELD.test(key)) {
        if (!same(current.config[key], value)) skippedShortcuts.count += 1;
        return false;
      }
      return !same(current.config[key], value);
    });
    const enabled = current.enabled === wanted.enabled ? null : wanted.enabled;
    if (enabled !== null || config.length > 0) plan.builtins.push({ id, enabled, config });
  }
  for (const [key, incoming] of Object.entries(profile.settings)) {
    if (!local.isSettingKey(key)) continue;
    const change = planSetting(key, incoming, local.readSetting(key), skipShortcuts, skippedShortcuts);
    if (!change) continue;
    plan.writes[key] = change.write;
    plan.settings.push({ key, fields: change.fields });
  }
  for (const [plugin, commands] of Object.entries(profile.shortcuts?.plugins ?? {})) {
    for (const [command, keybinding] of Object.entries(commands)) {
      if (skipShortcuts) skippedShortcuts.count += 1;
      else plan.shortcuts.push({ plugin, command, keybinding });
    }
  }
  plan.skipped.shortcuts = skippedShortcuts.count;
  return plan;
}

export function planIsEmpty(plan: ProfilePlan): boolean {
  return (
    plan.install.length + plan.manual.length + plan.switches.length + plan.configs.length + plan.builtins.length + plan.settings.length + plan.shortcuts.length === 0
  );
}

export function settingChangeCount(plan: ProfilePlan): number {
  return plan.settings.reduce((total, change) => total + Math.max(change.fields.length, 1), 0);
}
