import type { LocaleCode } from "../../../i18n/index.ts";
import type { PinyinOf } from "../../../lib/pinyin/pinyin.ts";
import type { SettingsCategory } from "../../../features/plugin-kernel/settingsCategories.ts";
import { pinyinHasWord, textHasWord, wordVariants } from "../searchMatch.ts";
import { searchWords, type SettingsSearchEntry } from "../settingsSearch.ts";

export type SearchHit = { page: SettingsCategory; title: string; group: string; description?: string; score: number };

const TITLE = 3;
const PINYIN = 2;
const OPTION = 2;
const DESCRIPTION = 1;

function variantScore(variant: string, entry: SettingsSearchEntry, locales: readonly LocaleCode[], pinyin: PinyinOf | null) {
  let best = 0;
  for (const locale of locales) {
    const text = entry[locale];
    if (textHasWord(text.title, variant)) return TITLE;
    if (text.options?.some((option) => textHasWord(option, variant))) best = Math.max(best, OPTION);
    if (text.description && textHasWord(text.description, variant)) best = Math.max(best, DESCRIPTION);
  }
  if (pinyinHasWord(entry["zh-CN"].title, variant, pinyin)) best = Math.max(best, PINYIN);
  return best;
}

export function searchSettingsRows(
  query: string,
  entries: readonly SettingsSearchEntry[],
  locale: LocaleCode,
  locales: readonly LocaleCode[],
  pinyin: PinyinOf | null,
): SearchHit[] {
  const words = searchWords(query);
  if (words.length === 0) return [];
  const hits: SearchHit[] = [];
  for (const entry of entries) {
    let score = 0;
    for (const word of words) {
      const found = Math.max(...wordVariants(word).map((variant) => variantScore(variant, entry, locales, pinyin) - (variant === word ? 0 : 0.5)));
      if (found <= 0) {
        score = 0;
        break;
      }
      score += found;
    }
    if (score > 0) {
      const text = entry[locale];
      hits.push({ page: entry.page, title: text.title, group: text.group, description: text.description, score });
    }
  }
  return hits.sort((left, right) => right.score - left.score);
}
