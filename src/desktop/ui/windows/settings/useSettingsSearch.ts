import { useCallback, useEffect, useState } from "react";
import { LOCALE_CODES, useLocale, useTranslation } from "../../i18n";
import { usePinyin } from "../../lib/pinyin/usePinyin";
import { isMacOS } from "../../lib/platform";
import { entryOf, searchCategories, settingsGroups, sidebarItemOf, type SettingsCategory, type TabbedCategory } from "./categories";
import { queryWantsPinyin } from "./marketSearch";
import { getCachedSearchEntries, loadSearchEntries } from "./searchEntries";
import { pinyinHasWord } from "./searchMatch";
import { searchSettingsRows, searchWords, visibleSearchEntries, type SettingsRowHit, type SettingsSearchEntry } from "./settingsSearch";
import { useIslandTopInset } from "./useIslandTopInset";

const NO_ENTRIES: SettingsSearchEntry[] = [];

type Options = {
  rows?: boolean;
  groups?: ReturnType<typeof settingsGroups>;
  since?: ReadonlySet<string>;
  sincePages?: ReadonlySet<string>;
};

export function useSettingsSearch(query: string, { rows = true, groups = settingsGroups(), since, sincePages }: Options = {}) {
  const text = useTranslation().settings.categories;
  const { locale } = useLocale();
  const [entries, setEntries] = useState<SettingsSearchEntry[]>(() => getCachedSearchEntries() ?? NO_ENTRIES);
  const searching = query.trim() !== "";
  const pinyin = usePinyin(searching && queryWantsPinyin(query));
  const topInset = useIslandTopInset(searching);
  const preload = useCallback(() => {
    if (!rows) return;
    const loaded = getCachedSearchEntries();
    if (loaded) {
      setEntries(loaded);
      return;
    }
    void loadSearchEntries()
      .then(setEntries)
      .catch((error: unknown) => console.error("Failed to load settings search index", error));
  }, [rows]);
  useEffect(() => {
    if (searching) preload();
  }, [preload, searching]);

  const label = (page: SettingsCategory) => (entryOf(page) ? text.tabs[page as TabbedCategory] : text[page]);
  const describe = (page: SettingsCategory) => {
    const group = groups.find((other) => other.categories.includes(sidebarItemOf(page)))?.label;
    const entry = entryOf(page);
    return `${text[page]} ${entry ? `${text.tabs[page as TabbedCategory]} ${text.entries[entry]}` : ""} ${group ? text.groups[group] : ""} ${text.keywords[page]}`;
  };
  const words = searchWords(query);
  const byText = searchCategories(query, describe);
  const matches = searching && pinyin
    ? searchCategories("", describe).filter((page) => byText.includes(page) || (locale === "zh-CN" && words.every((word) => pinyinHasWord(label(page), word, pinyin))))
    : byText;
  const hits: SettingsRowHit[] = rows && searching
    ? searchSettingsRows(query, visibleSearchEntries(entries, { mac: isMacOS, topInset }), locale, LOCALE_CODES, describe, since, sincePages, pinyin)
    : [];
  return { searching, matches, hits, preload };
}
