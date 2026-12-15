import { useCallback, useEffect, useState } from "react";
import { LOCALE_CODES, useLocale, useTranslation } from "../../i18n";
import { usePinyin } from "../../lib/pinyin/usePinyin";
import { isMacOS } from "../../lib/platform";
import { entryOf, searchCategories, settingsGroups, sidebarItemOf, type SettingsCategory, type TabbedCategory } from "./categories";
import { queryWantsPinyin } from "./marketSearch";
import { getCachedSearchEntries, loadSearchEntries } from "./searchEntries";
import { pinyinHasWord } from "./searchMatch";
import { looserQueries, pageScore, searchSettingsRows, searchWords, visibleSearchEntries, type SettingsRowHit, type SettingsSearchEntry } from "./settingsSearch";
import { useIslandTopInset } from "./useIslandTopInset";

const NO_ENTRIES: SettingsSearchEntry[] = [];

type Options = {
  rows?: boolean;
  groups?: ReturnType<typeof settingsGroups>;
  since?: ReadonlySet<string>;
  sincePages?: ReadonlySet<string>;
  hidden?: ReadonlySet<SettingsCategory>;
};

export function useSettingsSearch(query: string, { rows = true, groups = settingsGroups(), since, sincePages, hidden }: Options = {}) {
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
  const textOf = (page: SettingsCategory) => {
    const group = groups.find((other) => other.categories.includes(sidebarItemOf(page)))?.label;
    const entry = entryOf(page);
    return { name: entry ? `${label(page)} ${text[page]}` : text[page], entry: entry ? text.entries[entry] : "", group: group ? text.groups[group] : "", keywords: text.keywords[page] };
  };
  const describe = (page: SettingsCategory) => Object.values(textOf(page)).join(" ");
  const visible = visibleSearchEntries(entries, { mac: isMacOS, topInset, hidden });
  const run = (asked: string) => {
    const words = searchWords(asked);
    const byText = searchCategories(asked, describe);
    const found = searching && pinyin
      ? searchCategories("", describe).filter((page) => byText.includes(page) || (locale === "zh-CN" && words.every((word) => pinyinHasWord(label(page), word, pinyin))))
      : byText;
    const scores = new Map(found.map((page) => [page, pageScore({ ...textOf(page), name: label(page) }, asked)]));
    const matches = searching ? [...found].sort((left, right) => scores.get(right)! - scores.get(left)!) : found;
    const hits: SettingsRowHit[] = rows && searching
      ? searchSettingsRows(asked, visible, locale, LOCALE_CODES, describe, since, sincePages, pinyin, label)
      : [];
    return { matches, hits, used: asked, loose: asked !== query };
  };
  let result = run(query);
  if (searching && result.matches.length + result.hits.length === 0) {
    const keywords = Object.values(text.keywords).join(" ");
    for (const looser of looserQueries(query, keywords)) {
      const next = run(looser);
      if (next.matches.length + next.hits.length === 0) continue;
      result = next;
      break;
    }
  }
  return { searching, ...result, preload };
}
