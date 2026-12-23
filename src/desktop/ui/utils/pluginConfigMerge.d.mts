import type { PluginSettings } from "./pluginConfigKeys.mjs";

export type ConfigPlan = { values: PluginSettings; held: string[]; kept: string[] };

export type AddressMove = { key: string; value: string; current: string | null; weaker?: boolean };

export function addressMoves(before: PluginSettings, after: PluginSettings, besideKey: boolean): AddressMove[];
export function isSafeStep(patch: PluginSettings, here?: { values?: PluginSettings; hasSecrets?: boolean }): boolean;
export function touchesAddress(patch: PluginSettings, here?: { values?: PluginSettings; hasSecrets?: boolean }): boolean;
export function planConfig(
  wanted: PluginSettings,
  here?: { values?: PluginSettings; schema?: unknown; localKeys?: readonly string[] | null; hasSecrets?: boolean; ignoredKeys?: readonly string[] },
  moveAddresses?: boolean,
): ConfigPlan;
