import type { LocaleCode } from "../../i18n";
import { en as enPosition } from "../../i18n/sections/settings/position.ts";
import type { PinyinOf } from "../../lib/pinyin/pinyin.ts";
import type { SettingsCategory } from "./categories";
import { aliasesOf, knownWords, normalizeSearchText, pinyinHasWord, plainQuery, textHasWord, wordsInside, wordVariants } from "./searchMatch.ts";

export { normalizeSearchText } from "./searchMatch.ts";

export type SettingsRowText = {
  group: string;
  title: string;
  description?: string;
  options?: string[];
};

export type SettingsSearchEntry = {
  page: SettingsCategory;
  since?: string;
  os?: "mac" | "windows";
  mac?: Record<LocaleCode, string>;
} & Record<LocaleCode, SettingsRowText>;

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
const ON_NAMED_PAGE = 2;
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

export type PageText = { name: string; entry: string; group: string; keywords: string };

function pageWordScore({ name, entry, group, keywords }: PageText, word: string) {
  if (normalizeSearchText(name) === word) return 6;
  if (textHasWord(name, word)) return 5;
  const means = aliasesOf(word);
  if (means.some((alias) => textHasWord(name, alias))) return 4;
  if (textHasWord(entry, word)) return 3;
  if (keywords.split(/\s+/).some((keyword) => normalizeSearchText(keyword) === word)) return 2;
  if (textHasWord(keywords, word)) return 1.5;
  if (means.some((alias) => textHasWord(`${entry} ${keywords}`, alias))) return 1;
  return textHasWord(group, word) ? 0.5 : 0;
}

export function pageScore(text: PageText, query: string) {
  return searchWords(query).reduce((sum, word) => sum + pageWordScore(text, word), 0);
}

const EMPTY_WORDS = new Set(["设置", "功能", "选项", "浮屿", "软件", "电脑", "怎么", "打开", "关闭"]);

export function looserQueries(query: string, keywords: string): string[] {
  const words = wordsInside(plainQuery(query), [...knownWords(), ...keywords.split(/\s+/)]).filter((word) => !EMPTY_WORDS.has(word));
  return words.length === 0 ? [] : [...new Set([words.join(" "), ...[...words].sort((left, right) => right.length - left.length)])];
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
  pageName: (page: SettingsCategory) => string = () => "",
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
  const rank = (hit: SettingsRowHit) => hit.score + (words.every((word) => textHasWord(pageName(hit.page), word)) ? ON_NAMED_PAGE : 0);
  return hits.sort((a, b) => rank(b) - rank(a));
}

function macEntry(entry: SettingsSearchEntry): SettingsSearchEntry {
  if (!entry.mac) return entry;
  const renamed = (locale: LocaleCode): SettingsRowText => ({ ...entry[locale], title: entry.mac![locale], options: [...(entry[locale].options ?? []), entry[locale].title] });
  return { ...entry, "zh-CN": renamed("zh-CN"), en: renamed("en") };
}

export function visibleSearchEntries(
  entries: readonly SettingsSearchEntry[],
  { mac, topInset, hidden }: { mac: boolean; topInset: boolean; hidden?: ReadonlySet<SettingsCategory> },
): readonly SettingsSearchEntry[] {
  const base = mac
    ? entries.filter((entry) => entry.os !== "windows").map(macEntry)
    : entries.filter((entry) => entry.os !== "mac" && (topInset || entry.page !== "appearance" || entry.en.title !== enPosition.topBar));
  return hidden && hidden.size > 0 ? base.filter((entry) => !hidden.has(entry.page)) : base;
}

export function isTitleHit(hit: SettingsRowHit | undefined, query: string) {
  return hit !== undefined && hit.score >= searchWords(query).length * TITLE;
}
