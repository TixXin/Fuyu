import type { ServiceDefinition } from "../define.mjs";

export type SettingsKvAllowedKey = "fuyu-desktop-widgets";

export declare const SETTINGS_KV_KEYS: readonly ["fuyu-desktop-widgets"];

export type SettingsKvKeyEntry = {
  key: SettingsKvAllowedKey;
  permission: string;
  declared: boolean;
};

export type SettingsKvSnapshot = {
  key: string;
  raw: string | null;
  version: number;
  bootstrapping: boolean;
};

export type SettingsKvCasResult = {
  conflict: boolean;
  raw: string | null;
  version: number;
};

export type SettingsKvChangedEvent = {
  keys: string[];
};

export type SettingsKvMethods = {
  keys(): { keys: SettingsKvKeyEntry[] };
  get(params: { key: string }): SettingsKvSnapshot;
  cas(params: { key: string; before?: string | null; expectedVersion?: number | null; after: string }): SettingsKvCasResult;
};

export type SettingsKvEvents = {
  changed: SettingsKvChangedEvent;
};

/** @since 0.3.19-beta.7 */
export const settingsKvV1: ServiceDefinition<SettingsKvMethods, SettingsKvEvents, {}>;
