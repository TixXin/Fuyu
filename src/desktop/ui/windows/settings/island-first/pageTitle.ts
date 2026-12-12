import type { SettingsCategoriesText } from "../../../i18n/sections/settings/categories.ts";
import type { SettingsCategory } from "../../../features/plugin-kernel/settingsCategories.ts";
import { entryOf } from "../categories";

export function pageTitle(text: SettingsCategoriesText, page: SettingsCategory): string {
  return entryOf(page) && page in text.tabs ? text.tabs[page as keyof SettingsCategoriesText["tabs"]] : text[page];
}

export function pageLabel(text: SettingsCategoriesText, page: SettingsCategory): string {
  const own = pageTitle(text, page);
  const entry = entryOf(page);
  if (!entry || entry === page) return own;
  const head = (text.entries as Record<string, string>)[entry] ?? pageTitle(text, entry);
  return head === own ? own : `${head} · ${own}`;
}
