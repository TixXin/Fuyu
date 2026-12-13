import type { LocaleCode } from "../../i18n";
import { en as enExpand } from "../../i18n/sections/settings/expand.ts";
import { en as enPosition } from "../../i18n/sections/settings/position.ts";
import type { PinyinOf } from "../../lib/pinyin/pinyin.ts";
import type { SettingsCategory } from "./categories";
import { aliasesOf, normalizeSearchText, pinyinHasWord, plainQuery, textHasWord, wordVariants } from "./searchMatch.ts";

export { normalizeSearchText } from "./searchMatch.ts";

export type SettingsRowText = {
  group: string;
  title: string;
  description?: string;
  options?: string[];
};

export type SettingsSearchEntry = { page: SettingsCategory; since?: string } & Record<LocaleCode, SettingsRowText>;

export type SettingsRowHit = {
  page: SettingsCategory;
  text: SettingsRowText;
  score: number;
  isNew?: boolean;
};

const WHATS_NEW = 100;
const TITLE = 3;
const OPTION = 2;
const DESCRIPTION = 1;
const ALIAS = 1.5;
const PINYIN = 1.25;
export const MAX_HITS_PER_PAGE = 5;

const WHATS_NEW_QUERIES = new Set(["new", "whatsnew", "新", "新增", "新功能", "本版新增"]);

export function isWhatsNewQuery(query: string) {
  return WHATS_NEW_QUERIES.has(normalizeSearchText(query));
}

export function searchWords(query: string) {
  const plain = plainQuery(query);
  const whole = normalizeSearchText(plain);
  if (aliasesOf(whole).length > 0) return [whole];
  return plain.split(/\s+/).map(normalizeSearchText).filter(Boolean);
}

function wordScore(word: string, entry: SettingsSearchEntry, locales: readonly LocaleCode[]) {
  let best = 0;
  for (const locale of locales) {
    const text = entry[locale];
    if (textHasWord(text.title, word)) return TITLE;
    if (text.options?.some((option) => textHasWord(option, word))) best = Math.max(best, OPTION);
    if (text.description && textHasWord(text.description, word)) best = Math.max(best, DESCRIPTION);
  }
  return best;
}

function rowScore(word: string, entry: SettingsSearchEntry, locales: readonly LocaleCode[], pinyin: PinyinOf | null) {
  const own = wordScore(word, entry, locales);
  if (own > 0) return own;
  if (wordVariants(word).some((other) => other !== word && wordScore(other, entry, locales) >= OPTION)) return ALIAS;
  return pinyinHasWord(entry["zh-CN"].title, word, pinyin) ? PINYIN : 0;
}

export function pageHasWord(text: string, word: string) {
  return textHasWord(text, word) || aliasesOf(word).some((alias) => textHasWord(text, alias));
}

export function searchSettingsRows(
  query: string,
  entries: readonly SettingsSearchEntry[],
  locale: LocaleCode,
  locales: readonly LocaleCode[],
  pageText: (page: SettingsCategory) => string,
  activeSince?: ReadonlySet<string>,
  activePages?: ReadonlySet<string>,
  pinyin: PinyinOf | null = null,
): SettingsRowHit[] {
  const words = searchWords(query);
  if (words.length === 0) return [];
  const whatsNewSearch = Boolean(activeSince && activeSince.size > 0 && isWhatsNewQuery(query));
  const pages = new Map<SettingsCategory, string>();
  const hits: SettingsRowHit[] = [];
  for (const entry of entries) {
    const isNew = Boolean(entry.since && activeSince?.has(entry.since) && (!activePages || activePages.has(entry.page)));
    if (whatsNewSearch && isNew) {
      hits.push({ page: entry.page, text: entry[locale], score: WHATS_NEW, isNew: true });
      continue;
    }
    let page = pages.get(entry.page);
    if (page === undefined) pages.set(entry.page, (page = pageText(entry.page)));
    let score = 0;
    let inRow = false;
    let all = true;
    for (const word of words) {
      const found = rowScore(word, entry, locales, pinyin);
      if (found > 0) {
        score += found;
        inRow = true;
      } else if (!textHasWord(page, word)) {
        all = false;
        break;
      }
    }
    if (all && inRow) hits.push({ page: entry.page, text: entry[locale], score, ...(isNew ? { isNew: true } : {}) });
  }
  return hits.sort((a, b) => b.score - a.score);
}

export function visibleSearchEntries(
  entries: readonly SettingsSearchEntry[],
  { mac, topInset }: { mac: boolean; topInset: boolean },
): readonly SettingsSearchEntry[] {
  return entries.filter((entry) => {
    if (!mac && entry.page === "behavior" && (entry.en.title === enExpand.hoverHaptic || entry.en.title === enExpand.hoverHapticStrength)) {
      return false;
    }
    if ((mac || !topInset) && entry.page === "appearance" && entry.en.title === enPosition.topBar) {
      return false;
    }
    return true;
  });
}

export function isTitleHit(hit: SettingsRowHit | undefined, query: string) {
  return hit !== undefined && hit.score >= searchWords(query).length * TITLE;
}
