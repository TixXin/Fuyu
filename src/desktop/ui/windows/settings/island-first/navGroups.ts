import type { LucideIcon } from "lucide-react";
import type { SettingsCategoriesText } from "../../../i18n/sections/settings/categories.ts";
import { entryOf, type SettingsCategory } from "../categories";
import { pageTitle } from "./pageTitle";
import type { SideNavGroup, SideNavItem } from "./SideNav";

type Draft = { key: string; heading: string | null; items: SideNavItem[] };

export function listGroups(
  pages: readonly SettingsCategory[],
  text: SettingsCategoriesText,
  icon: (page: SettingsCategory) => LucideIcon,
  dim: (page: SettingsCategory) => boolean,
): SideNavGroup[] {
  const drafts: Draft[] = [];
  for (const page of pages) {
    const owner = entryOf(page);
    const key = owner ?? page;
    const item: SideNavItem = { id: page, label: pageTitle(text, page), icon: icon(page), dim: dim(page) };
    const last = drafts[drafts.length - 1];
    if (last && last.key === key) last.items.push(item);
    else drafts.push({ key, heading: owner ? (text.entries as Record<string, string>)[owner] ?? text[owner] : null, items: [item] });
  }
  return drafts.map((draft) => (draft.items.length === 1
    ? { heading: null, items: [{ ...draft.items[0], label: draft.heading ?? draft.items[0].label }] }
    : { heading: draft.heading, items: draft.items }));
}
