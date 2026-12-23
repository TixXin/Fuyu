export type PluginSettings = Record<string, unknown>;
export type AddressEntry = { key: string; value: string };
export type PlacedAddress = AddressEntry & { at: string };

export const SECRET_WORDS: readonly string[];
export const LEGACY_SECRET_WORDS: readonly string[];
export function isPlainObject(value: unknown): value is PluginSettings;
export function isLocal(key: string, value: unknown): boolean;
export function holdsLocal(value: unknown): boolean;
export function isBlank(value: unknown): boolean;
export function looksSecret(field: string, words?: readonly string[]): boolean;
export function keyWords(key: string): string[];
export function takeLocal(config: PluginSettings, declared?: readonly string[]): { kept: PluginSettings; local: string[] };
export function listedKeys(...lists: readonly unknown[]): string[];
export function declaredLocalKeys(schema: unknown): string[];
export function addressesOf(config: PluginSettings): AddressEntry[];
export function addressEntries(config: PluginSettings, besideKey?: boolean): PlacedAddress[];
export function openEntries(
  config: PluginSettings,
  options?: { labelOf?: (item: unknown, index: number, list: readonly unknown[], name: string, key: string) => string | number; besideKey?: boolean },
): (PlacedAddress & { address: boolean })[];
