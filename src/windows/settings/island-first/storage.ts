import { readString, writeString } from "../../../lib/storage.ts";

export const SETTINGS_LAYOUT_STORAGE_KEY = "fuyu-settings-layout";

export const SETTINGS_LAYOUTS = ["island", "classic"] as const;
export type SettingsLayout = (typeof SETTINGS_LAYOUTS)[number];

export const DEFAULT_SETTINGS_LAYOUT: SettingsLayout = "island";

export function normalizeSettingsLayout(value: unknown): SettingsLayout {
  return SETTINGS_LAYOUTS.find((layout) => layout === value) ?? DEFAULT_SETTINGS_LAYOUT;
}

export function loadSettingsLayout(): SettingsLayout {
  return normalizeSettingsLayout(readString(SETTINGS_LAYOUT_STORAGE_KEY));
}

export function saveSettingsLayout(layout: SettingsLayout): void {
  writeString(SETTINGS_LAYOUT_STORAGE_KEY, layout);
}
