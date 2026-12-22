import type { PluginSettings } from "./pluginConfigKeys.mjs";

export type ConfigPlan = { values: PluginSettings; held: string[]; kept: string[] };

export function planConfig(
  wanted: PluginSettings,
  here?: { values?: PluginSettings; schema?: unknown; localKeys?: readonly string[] | null; hasSecrets?: boolean },
  moveAddresses?: boolean,
): ConfigPlan;
