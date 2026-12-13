import type { SettingsCategoriesText } from "../../i18n/sections/settings/categories.ts";
import { entryOf, parentOf, type SettingsCategory, type TabbedCategory } from "./categories.ts";

function ownTitle(text: SettingsCategoriesText, page: SettingsCategory): string {
  return entryOf(page) ? text.tabs[page as TabbedCategory] : text[page];
}

function headTitle(text: SettingsCategoriesText, page: SettingsCategory): string {
  const owner = entryOf(page);
  return owner ? text.entries[owner] : text[page];
}

export function pagePath(text: SettingsCategoriesText, page: SettingsCategory): string {
  const parent = parentOf(page);
  const parts = parent ? [headTitle(text, parent), ownTitle(text, page)] : [headTitle(text, page), ownTitle(text, page)];
  return parts[0] === parts[1] ? parts[0] : parts.join(" › ");
}
