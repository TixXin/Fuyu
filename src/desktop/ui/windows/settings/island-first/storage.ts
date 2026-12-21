import { readString, writeString } from "../../../lib/storage.ts";

export const SETTINGS_LAYOUT_STORAGE_KEY = "fuyu-settings-layout";

export const COLUMNS_SETTINGS_LAYOUT = "fuyu:columns";
export const SEVEN_SETTINGS_LAYOUT = "fuyu:seven";
export const SETTINGS_LAYOUTS = ["classic", "island", COLUMNS_SETTINGS_LAYOUT, SEVEN_SETTINGS_LAYOUT] as const;
export type BuiltinSettingsLayout = (typeof SETTINGS_LAYOUTS)[number];
export type SettingsLayout = string;

export const DEFAULT_SETTINGS_LAYOUT: BuiltinSettingsLayout = "classic";

const EXTERNAL_LAYOUT_ID_PATTERN = /^[a-z0-9@][a-z0-9._/@-]*:[a-z0-9][a-z0-9._-]*$/;

export function isBuiltinSettingsLayout(value: string): value is BuiltinSettingsLayout {
  return (SETTINGS_LAYOUTS as readonly string[]).includes(value);
}

export function hasNativeDefaultSize(value: string): boolean {
  return value === "classic" || value === "island";
}

export function isValidSettingsLayoutId(value: unknown): value is string {
  if (typeof value !== "string" || value.length === 0 || value.length > 64 || value.includes("..")) return false;
  return isBuiltinSettingsLayout(value) || EXTERNAL_LAYOUT_ID_PATTERN.test(value);
}

export function normalizeSettingsLayout(value: unknown): SettingsLayout {
  return isValidSettingsLayoutId(value) ? value : DEFAULT_SETTINGS_LAYOUT;
}

export function loadSettingsLayout(): SettingsLayout {
  return normalizeSettingsLayout(readString(SETTINGS_LAYOUT_STORAGE_KEY));
}

export function saveSettingsLayout(layout: SettingsLayout): void {
  writeString(SETTINGS_LAYOUT_STORAGE_KEY, normalizeSettingsLayout(layout));
}
