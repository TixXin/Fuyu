import type { PinyinOf } from "../../lib/pinyin/pinyin.ts";

export type SearchLabel = { "zh-CN": string; en: string };

export type SearchSourceMeta = {
  id: string;
  label: SearchLabel;
  icon: string | null;
  keyword: string | null;
  order: number;
};

export type SearchEntry = {
  source: string;
  id: string;
  title: string;
  subtitle?: string;
  icon?: string;
  keywords?: string[];
  keyword?: string;
  dedupe?: string;
  score?: number;
};

export type SearchInput = { text: string; source: string | null; itemKeyword: string | null };

export type UsageMap = Readonly<Record<string, { count: number; at: number }>>;

export type RankedEntry = SearchEntry & { rank: number };

export const VISIBLE_RESULTS = 8;

const DAY_MS = 86_400_000;
const HAN = /[㐀-鿿]/;
const ASCII = /^[a-z0-9 ]+$/;
const WORD_SPLIT = /[\s\-_.·/\\()[\]]+/;

export const usageKey = (source: string, id: string) => `${source}\u0000${id}`;

export function parseInput(raw: string, sources: readonly SearchSourceMeta[], catalog: readonly SearchEntry[]): SearchInput {
  const trimmed = raw.trim();
  const match = /^(\S+)\s+(.*)$/s.exec(trimmed);
  if (match) {
    const token = match[1].toLowerCase();
    const source = sources.find((item) => item.keyword === token);
    if (source) return { text: match[2].trim(), source: source.id, itemKeyword: null };
    if (catalog.some((item) => item.keyword === token)) return { text: match[2].trim(), source: null, itemKeyword: token };
  }
  return { text: trimmed, source: null, itemKeyword: null };
}

function initialsOf(value: string): string {
  const words = value
    .replace(/([a-z])([A-Z])/g, "$1 $2")
    .split(WORD_SPLIT)
    .filter(Boolean);
  return words.map((word) => word[0]).join("").toLowerCase();
}

function isSubsequence(query: string, value: string): boolean {
  let at = 0;
  for (const char of value) {
    if (char === query[at]) at += 1;
    if (at === query.length) return true;
  }
  return false;
}

const pinyinCache = new Map<string, { full: string; initials: string }>();

function pinyinFor(value: string, pinyin: PinyinOf): { full: string; initials: string } {
  let entry = pinyinCache.get(value);
  if (!entry) {
    entry = pinyin(value);
    if (pinyinCache.size > 5000) pinyinCache.clear();
    pinyinCache.set(value, entry);
  }
  return entry;
}

export function matchScore(query: string, candidate: string, pinyin: PinyinOf | null): number {
  const q = query.trim().toLowerCase();
  if (!q) return 0;
  const value = candidate.toLowerCase();
  if (value === q) return 1;
  if (value.startsWith(q)) return 0.9;
  if (q.length > 1 && initialsOf(candidate).startsWith(q)) return 0.8;
  const spellable = pinyin !== null && ASCII.test(q) && HAN.test(candidate);
  const spelled = spellable ? pinyinFor(candidate, pinyin) : null;
  const compact = q.replace(/ /g, "");
  if (spelled && compact && spelled.initials.startsWith(compact)) return 0.8;
  if (spelled && compact && spelled.full.startsWith(compact)) return 0.75;
  if (value.includes(q)) return 0.6;
  if (spelled && compact.length > 1 && (spelled.full.includes(compact) || spelled.initials.includes(compact))) return 0.55;
  const words = q.split(" ").filter(Boolean);
  if (words.length > 1 && words.every((word) => value.includes(word))) return 0.5;
  if (q.length > 1 && !q.includes(" ") && isSubsequence(q, value)) return 0.4;
  return 0;
}

export function entryScore(query: string, entry: SearchEntry, pinyin: PinyinOf | null): number {
  let best = matchScore(query, entry.title, pinyin);
  for (const keyword of entry.keywords ?? []) {
    if (best >= 0.9) break;
    best = Math.max(best, matchScore(query, keyword, pinyin) * 0.9);
  }
  return best;
}

export function usageBoost(usage: UsageMap, entry: SearchEntry, now: number): number {
  const used = usage[usageKey(entry.source, entry.id)];
  if (!used) return 0;
  return Math.min(used.count, 10) * 2 + (now - used.at < DAY_MS ? 5 : 0);
}

type RankInput = {
  input: SearchInput;
  catalog: readonly SearchEntry[];
  found: readonly SearchEntry[];
  sources: readonly SearchSourceMeta[];
  usage: UsageMap;
  now: number;
  pinyin: PinyinOf | null;
  limit?: number;
};

function recent({ catalog, usage, limit = VISIBLE_RESULTS }: RankInput): RankedEntry[] {
  return catalog
    .map((entry) => ({ entry, used: usage[usageKey(entry.source, entry.id)] }))
    .filter((item) => item.used !== undefined)
    .sort((a, b) => (b.used?.at ?? 0) - (a.used?.at ?? 0))
    .slice(0, limit)
    .map(({ entry, used }) => ({ ...entry, rank: used?.at ?? 0 }));
}

export function rankEntries(options: RankInput): RankedEntry[] {
  const { input, catalog, found, sources, usage, now, pinyin, limit = VISIBLE_RESULTS } = options;
  if (!input.text && !input.itemKeyword && !input.source) return recent(options);
  const order = new Map(sources.map((source) => [source.id, source.order]));
  const scored: RankedEntry[] = [];
  for (const entry of catalog) {
    if (input.source !== null && entry.source !== input.source) continue;
    if (input.itemKeyword !== null) {
      if (entry.keyword === input.itemKeyword) scored.push({ ...entry, rank: 1000 });
      continue;
    }
    const score = input.text ? entryScore(input.text, entry, pinyin) : 0.5;
    if (score > 0) scored.push({ ...entry, rank: score * 100 + usageBoost(usage, entry, now) });
  }
  if (input.itemKeyword === null) {
    for (const entry of found) {
      if (input.source !== null && entry.source !== input.source) continue;
      scored.push({ ...entry, rank: (entry.score ?? 0.5) * 100 + usageBoost(usage, entry, now) });
    }
  }
  const kept = new Map<string, RankedEntry>();
  const loose: RankedEntry[] = [];
  for (const entry of scored) {
    if (!entry.dedupe) {
      loose.push(entry);
      continue;
    }
    const seen = kept.get(entry.dedupe);
    if (!seen || seen.rank < entry.rank) kept.set(entry.dedupe, entry);
  }
  return [...loose, ...kept.values()]
    .sort(
      (a, b) =>
        b.rank - a.rank ||
        (order.get(a.source) ?? 100) - (order.get(b.source) ?? 100) ||
        a.title.length - b.title.length ||
        a.title.localeCompare(b.title),
    )
    .slice(0, limit);
}

export function recordUse(usage: UsageMap, entry: Pick<SearchEntry, "source" | "id">, now: number, max = 300): Record<string, { count: number; at: number }> {
  const key = usageKey(entry.source, entry.id);
  const entries = Object.entries({ ...usage, [key]: { count: (usage[key]?.count ?? 0) + 1, at: now } });
  if (entries.length <= max) return Object.fromEntries(entries);
  return Object.fromEntries(entries.sort((a, b) => b[1].at - a[1].at).slice(0, max));
}
