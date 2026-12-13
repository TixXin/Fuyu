import type { SettingsCategory } from "../../../features/plugin-kernel/settingsCategories.ts";
import type { SettingsText } from "../../../i18n/sections/settings/index.ts";
import type { IslandSettings } from "../../../lib/settings/types.ts";
import { AGENT_FIELDS, FEATURE_FIELDS, NOTICE_FIELDS, SHORTCUT_FIELDS } from "./featureFields.ts";
import type { SettingField } from "./field.ts";
import { LOOK_FIELDS, MOTION_FIELDS, PLACE_FIELDS } from "./islandFields.ts";

export const SETTING_FIELDS: readonly SettingField[] = [
  ...LOOK_FIELDS,
  ...PLACE_FIELDS,
  ...MOTION_FIELDS,
  ...NOTICE_FIELDS,
  ...SHORTCUT_FIELDS,
  ...FEATURE_FIELDS,
  ...AGENT_FIELDS,
];

const BY_KEY = new Map(SETTING_FIELDS.map((item) => [item.key, item]));
const rowsByText = new WeakMap<SettingsText, ReadonlyMap<string, SettingField>>();

export function fieldOf(key: keyof IslandSettings): SettingField | undefined {
  return BY_KEY.get(key);
}

export function fieldAt(s: SettingsText, page: SettingsCategory, title: string): SettingField | undefined {
  let rows = rowsByText.get(s);
  if (!rows) rowsByText.set(s, (rows = new Map(SETTING_FIELDS.map((item) => [`${item.page}/${item.title(s)}`, item]))));
  return rows.get(`${page}/${title}`);
}
