import { readJson, writeJson } from "../../../lib/storage.ts";
import type { SettingField } from "./field.ts";

export const RECENT_SETTINGS_STORAGE_KEY = "fuyu-settings-recent";
export const RECENT_SETTINGS_MAX = 5;
export const BATCH_CHANGE_MIN = 4;

export function loadRecentSettings(fields: readonly SettingField[]): SettingField[] {
  const stored = readJson(RECENT_SETTINGS_STORAGE_KEY);
  if (!Array.isArray(stored)) return [];
  return [...new Set(stored)].flatMap((key) => fields.find((item) => item.key === key) ?? []).slice(0, RECENT_SETTINGS_MAX);
}

export function saveRecentSettings(recent: readonly SettingField[]) {
  writeJson(RECENT_SETTINGS_STORAGE_KEY, recent.map((item) => item.key));
}

export function withRecent(recent: readonly SettingField[], touched: readonly SettingField[]): readonly SettingField[] {
  if (touched.length === 0 || touched.length >= BATCH_CHANGE_MIN) return recent;
  if (touched.every((item, index) => recent[index] === item)) return recent;
  return [...touched, ...recent.filter((item) => !touched.includes(item))].slice(0, RECENT_SETTINGS_MAX);
}
