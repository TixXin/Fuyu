import { newLocalId, type DraftDoc, type DraftLocale } from "./draft.ts";
import { officialSample, SAMPLE_KEYS, type SampleKey, type SamplePlatform } from "./officialActions.ts";

export type TemplateKey = "blank" | "search" | "format" | "ai" | "command";
export const TEMPLATE_KEYS: readonly TemplateKey[] = ["search", "format", "ai", "command", "blank"];

export type SearchSite = { key: string; url: string };

export const SEARCH_SITES: readonly SearchSite[] = [
  { key: "Google", url: "https://www.google.com/search?q={{input|url}}" },
  { key: "Bing", url: "https://www.bing.com/search?q={{input|url}}" },
  { key: "DuckDuckGo", url: "https://duckduckgo.com/?q={{input|url}}" },
  { key: "百度", url: "https://www.baidu.com/s?wd={{input|url}}" },
  { key: "GitHub", url: "https://github.com/search?q={{input|url}}" },
  { key: "Wikipedia", url: "https://en.wikipedia.org/w/index.php?search={{input|url}}" },
  { key: "YouTube", url: "https://www.youtube.com/results?search_query={{input|url}}" },
  { key: "Bilibili", url: "https://search.bilibili.com/all?keyword={{input|url}}" },
  { key: "知乎", url: "https://www.zhihu.com/search?q={{input|url}}" },
  { key: "MDN", url: "https://developer.mozilla.org/search?q={{input|url}}" },
];

const SEARCH_TITLES: Record<DraftLocale, (site: string) => string> = {
  "zh-CN": (site) => `用 ${site} 搜`,
  en: (site) => `Search with ${site}`,
};

const TITLES: Record<TemplateKey, Record<DraftLocale, string>> = {
  blank: { "zh-CN": "新动作", en: "New action" },
  search: { "zh-CN": SEARCH_TITLES["zh-CN"](SEARCH_SITES[0].key), en: SEARCH_TITLES.en(SEARCH_SITES[0].key) },
  format: { "zh-CN": "整理 JSON 后复制", en: "Tidy JSON and copy" },
  ai: { "zh-CN": "让 AI 总结", en: "Summarize with AI" },
  command: { "zh-CN": "看 Git 版本", en: "Show Git version" },
};

const DONE: Record<DraftLocale, string> = { "zh-CN": "已复制", en: "Copied" };

export const isSampleKey = (key: string): key is SampleKey => (SAMPLE_KEYS as readonly string[]).includes(key);

export function sampleDoc(key: SampleKey, platform: SamplePlatform, id: string = newLocalId()): DraftDoc {
  const doc = officialSample(key, platform);
  delete doc.version;
  delete doc.engines;
  return { ...doc, id };
}

export function templateDoc(key: TemplateKey | SampleKey, locale: DraftLocale, id: string = newLocalId(), platform: SamplePlatform = "windows"): DraftDoc {
  if (isSampleKey(key)) return sampleDoc(key, platform, id);
  const title = TITLES[key][locale];
  switch (key) {
    case "blank":
      return { format: 1, id, title, accepts: { input: "text" }, steps: [{ type: "show", text: "{{input}}", actions: ["copy"] }] };
    case "search":
      return { format: 1, id, title, icon: "search", accepts: { input: "text", maxLength: 2000 }, steps: [{ type: "openUrl", url: SEARCH_SITES[0].url }] };
    case "format":
      return {
        format: 1,
        id,
        title,
        icon: "braces",
        accepts: { input: "text", match: "json" },
        steps: [
          { type: "transform", op: "json-format", text: "{{input}}" },
          { type: "copy", text: "{{prev}}" },
          { type: "show", text: DONE[locale] },
        ],
      };
    case "ai":
      return {
        format: 1,
        id,
        title,
        icon: "sparkles",
        accepts: { input: "text", minLength: 20 },
        steps: [
          { type: "ai", task: "summarize", text: "{{input}}" },
          { type: "show", text: "{{prev}}", actions: ["copy", "paste"] },
        ],
      };
    case "command":
      return {
        format: 1,
        id,
        title,
        icon: "terminal",
        steps: [
          { type: "run", program: "git", args: ["--version"] },
          { type: "show", text: "{{prev}}", actions: ["copy"] },
        ],
      };
  }
}

export function siteOf(url: unknown): SearchSite | null {
  return typeof url === "string" ? SEARCH_SITES.find((site) => site.url === url) ?? null : null;
}

function siteTitle(title: unknown, site: SearchSite): unknown {
  if (typeof title !== "string") return title;
  const locale = (["zh-CN", "en"] as const).find((one) => SEARCH_SITES.some((other) => SEARCH_TITLES[one](other.key) === title));
  return locale ? SEARCH_TITLES[locale](site.key) : title;
}

export function followSiteTitle(doc: DraftDoc, index: number, field: string): DraftDoc {
  const step = doc.steps[index];
  const site = field === "url" && step?.type === "openUrl" ? siteOf(step.url) : null;
  if (!site || doc.steps.filter((item) => item.type === "openUrl").length !== 1) return doc;
  const title = typeof doc.title === "object" && doc.title !== null && !Array.isArray(doc.title)
    ? Object.fromEntries(Object.entries(doc.title).map(([locale, text]) => [locale, siteTitle(text, site)]))
    : siteTitle(doc.title, site);
  return JSON.stringify(title) === JSON.stringify(doc.title) ? doc : { ...doc, title };
}
