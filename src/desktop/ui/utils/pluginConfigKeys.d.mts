export type PluginSettings = Record<string, unknown>;
export type AddressEntry = { key: string; value: string };
export type ConfigPlan = { values: PluginSettings; held: string[] };

export const SECRET_WORDS: readonly string[];
export const LEGACY_SECRET_WORDS: readonly string[];
export function isBlank(value: unknown): boolean;
export function looksSecret(field: string, words?: readonly string[]): boolean;
export function keyWords(key: string): string[];
export function takeLocal(config: PluginSettings, declared?: readonly string[]): { kept: PluginSettings; local: string[] };
export function listedKeys(...lists: readonly unknown[]): string[];
export function declaredLocalKeys(schema: unknown): string[];
export function addressesOf(config: PluginSettings): AddressEntry[];
export function movedAddressKeys(wanted: PluginSettings, current: PluginSettings): string[];
export function planConfig(
  wanted: PluginSettings,
  here?: { values?: PluginSettings; schema?: unknown; localKeys?: readonly string[] | null; hasSecrets?: boolean },
  moveAddresses?: boolean,
): ConfigPlan;
