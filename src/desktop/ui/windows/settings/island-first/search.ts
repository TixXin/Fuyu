import type { LocaleCode } from "../../../i18n/index.ts";
import type { PinyinOf } from "../../../lib/pinyin/pinyin.ts";
import type { SettingsCategory } from "../../../features/plugin-kernel/settingsCategories.ts";
import { aliasesOf, normalizeSearchText, textHasWord } from "../searchMatch.ts";
import { searchWords, type SettingsSearchEntry } from "../settingsSearch.ts";

export type SearchHit = { page: SettingsCategory; title: string; group: string; description?: string; score: number };

const SYNONYMS: readonly (readonly string[])[] = [
  ["提醒", "通知", "弹出", "横幅", "提示"],
  ["透明", "不透明度", "透明度", "变淡"],
  ["快捷键", "按键", "热键", "组合键"],
  ["声音", "音效", "提示音", "声音包", "音量"],
  ["歌词", "逐字"],
  ["剪贴板", "复制", "粘贴"],
  ["圆角", "超椭圆"],
  ["贴边", "隐藏", "收起"],
  ["opacity", "transparent", "transparency", "dim"],
  ["reminder", "notification", "alert", "notice", "banner"],
  ["shortcut", "hotkey", "keys"],
  ["sound", "audio", "volume"],
  ["agent", "claude", "codex"],
  ["lyrics", "karaoke"],
  ["clipboard", "copy", "paste"],
].map((group) => group.map(normalizeSearchText));

const TITLE = 3;
const PINYIN = 2;
const OPTION = 2;
const DESCRIPTION = 1;
const LATIN = /^[a-z]+$/;

export function wordVariants(word: string): string[] {
  const variants = new Set([word]);
  for (const group of SYNONYMS) if (group.includes(word)) group.forEach((other) => variants.add(other));
  aliasesOf(word).forEach((other) => variants.add(other));
  return [...variants];
}

const pinyinCache = new Map<string, { full: string; initials: string }>();

function pinyinFor(text: string, pinyin: PinyinOf) {
  let found = pinyinCache.get(text);
  if (!found) pinyinCache.set(text, (found = pinyin(text)));
  return found;
}

function variantScore(variant: string, entry: SettingsSearchEntry, locales: readonly LocaleCode[], pinyin: PinyinOf | null) {
  let best = 0;
  for (const locale of locales) {
    const text = entry[locale];
    if (textHasWord(text.title, variant)) return TITLE;
    if (text.options?.some((option) => textHasWord(option, variant))) best = Math.max(best, OPTION);
    if (text.description && textHasWord(text.description, variant)) best = Math.max(best, DESCRIPTION);
  }
  if (pinyin && LATIN.test(variant) && variant.length >= 2) {
    const { full, initials } = pinyinFor(entry["zh-CN"].title, pinyin);
    if (initials.includes(variant) || (variant.length >= 3 && full.includes(variant))) best = Math.max(best, PINYIN);
  }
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
