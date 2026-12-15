import { useEffect, useMemo, useState } from "react";
import { LOCALE_CODES, useLocale } from "../../../i18n";
import { usePinyin } from "../../../lib/pinyin/usePinyin";
import type { SettingsCategory } from "../categories";
import { getCachedSearchEntries, loadSearchEntries } from "../searchEntries";
import { isMacOS } from "../../../lib/platform";
import { visibleSearchEntries, type SettingsSearchEntry } from "../settingsSearch";
import { useIslandTopInset } from "../useIslandTopInset";
import { searchSettingsRows } from "./search";

export function useLayoutSearch(query: string, available: (page: SettingsCategory) => boolean, hidden?: ReadonlySet<SettingsCategory>) {
  const { locale } = useLocale();
  const [entries, setEntries] = useState<SettingsSearchEntry[] | null>(getCachedSearchEntries);
  const searching = query.trim() !== "";
  const pinyin = usePinyin(searching);
  const topInset = useIslandTopInset(searching);
  useEffect(() => {
    if (entries) return;
    let cancelled = false;
    void loadSearchEntries().then((loaded) => {
      if (!cancelled) setEntries(loaded);
    });
    return () => {
      cancelled = true;
    };
  }, [entries]);
  return useMemo(() => {
    if (!searching || !entries) return [];
    return searchSettingsRows(query, visibleSearchEntries(entries, { mac: isMacOS, topInset, hidden }).filter((entry) => available(entry.page)), locale, LOCALE_CODES, pinyin);
  }, [searching, entries, query, locale, pinyin, available, hidden, topInset]);
}
