import type { SettingsText } from "../../../i18n/sections/settings/index.ts";
import type { SettingsCategory } from "../../../features/plugin-kernel/settingsCategories.ts";
import { DEFAULT_SETTINGS } from "../../../lib/settings/settingsDefaults.ts";
import type { IslandSettings } from "../../../lib/settings/types.ts";

type Key = keyof IslandSettings;
type Text = (s: SettingsText) => string;

export interface SettingField {
  readonly key: Key;
  readonly compare: readonly Key[];
  readonly reset: readonly Key[];
  readonly page: SettingsCategory;
  readonly title: Text;
  readonly toggle: boolean;
  readonly offIndex: boolean;
  readonly choices?: (s: SettingsText) => Readonly<Record<string, string>>;
  readonly show?: (settings: IslandSettings, s: SettingsText) => string;
}

type Extra = { also?: readonly Key[]; mirrors?: readonly Key[]; offIndex?: boolean };

function field(key: Key, page: SettingsCategory, title: Text, extra: Extra, rest: Partial<SettingField> = {}): SettingField {
  const compare = [key, ...(extra.also ?? [])];
  return { key, compare, reset: [...compare, ...(extra.mirrors ?? [])], page, title, toggle: false, offIndex: extra.offIndex ?? false, ...rest };
}

export function toggle(key: Key, page: SettingsCategory, title: Text, extra: Extra = {}): SettingField {
  return field(key, page, title, extra, { toggle: true, show: (settings, s) => (settings[key] ? s.changed.on : s.changed.off) });
}

export function choice<K extends Key>(key: K, page: SettingsCategory, title: Text, choices: (s: SettingsText) => Readonly<Record<IslandSettings[K] & string, string>>, extra: Extra = {}): SettingField {
  return field(key, page, title, extra, { choices, show: (settings, s) => choices(s)[settings[key] as IslandSettings[K] & string] });
}

export function amount<K extends Key>(key: K, page: SettingsCategory, title: Text, format: (value: IslandSettings[K] & number, s: SettingsText) => string, extra: Extra = {}): SettingField {
  return field(key, page, title, extra, { show: (settings, s) => format(settings[key] as IslandSettings[K] & number, s) });
}

export function other(key: Key, page: SettingsCategory, title: Text, extra: Extra = {}, show?: SettingField["show"]): SettingField {
  return field(key, page, title, extra, { show });
}

export const percent = (value: number) => `${Math.round(value)}%`;
export const pixels = (value: number) => `${Math.round(value)} px`;
export const scale = (value: number) => `${value.toFixed(2)}x`;
export const count = (value: number) => String(value);
export const delay = (ms: number, s: SettingsText) => (ms === 0 ? s.expand.instant : s.layout.seconds(Number((ms / 1000).toFixed(2))));
export const idle = (seconds: number, s: SettingsText) => (seconds >= 60 && seconds % 60 === 0 ? s.layout.minutes(seconds / 60) : s.layout.seconds(seconds));

function same(left: unknown, right: unknown): boolean {
  if (left === right) return true;
  if (typeof left !== "object" || typeof right !== "object") return false;
  return JSON.stringify(left) === JSON.stringify(right);
}

export function isChanged(item: SettingField, settings: IslandSettings): boolean {
  return item.compare.some((key) => !same(settings[key], DEFAULT_SETTINGS[key]));
}

export function changedFields(fields: readonly SettingField[], settings: IslandSettings): SettingField[] {
  return fields.filter((item) => isChanged(item, settings));
}

export function touchedFields(fields: readonly SettingField[], before: IslandSettings, after: IslandSettings): SettingField[] {
  if (before === after) return [];
  return fields.filter((item) => item.compare.some((key) => !same(before[key], after[key])));
}

export function withDefaults(settings: IslandSettings, fields: readonly SettingField[]): IslandSettings {
  return { ...settings, ...Object.fromEntries(fields.flatMap((item) => item.reset.map((key) => [key, DEFAULT_SETTINGS[key]]))) };
}

export function defaultText(item: SettingField, s: SettingsText): string | null {
  return item.show?.(DEFAULT_SETTINGS, s) || null;
}

export function currentText(item: SettingField, settings: IslandSettings, s: SettingsText): string | null {
  return item.show?.(settings, s) || null;
}
