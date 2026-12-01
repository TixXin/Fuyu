import type { MarketActionDetails, MarketCatalogAction } from "@fuyu/plugin-services";

const loc = (zh: string, en: string) => ({ "zh-CN": zh, en });
const candidate = (version: string, more: Partial<NonNullable<MarketCatalogAction["candidate"]>> = {}) => ({ version, risk: "low" as const, publishedAt: "2026-11-18T00:00:00Z", fresh: false, warned: false, urgent: false, ...more });

const doc = (id: string, version: string, title: ReturnType<typeof loc>, url: string) => ({
  format: 1,
  id,
  version,
  title,
  description: loc("用选中的文字去搜", "Search for the selected text"),
  icon: "search",
  engines: { fuyu: ">=0.3.0" },
  accepts: { input: "text" },
  surfaces: ["selection", "clipboard"],
  steps: [
    { type: "transform", op: "trim", text: "{{input}}" },
    { type: "openUrl", url },
  ],
});

const action = (id: string, title: ReturnType<typeof loc>, description: ReturnType<typeof loc>, more: Partial<MarketCatalogAction> = {}): MarketCatalogAction => ({
  id,
  official: id.startsWith("@fuyu/"),
  publisher: { github: id.startsWith("@fuyu/") ? "TixXin" : id.split("/")[0].slice(1), official: id.startsWith("@fuyu/") },
  title,
  description,
  icon: "search",
  keywords: [],
  platforms: null,
  risk: "low",
  firstPublishedAt: "2026-11-01T00:00:00Z",
  latestVersion: "1.0.0",
  installed: null,
  installedVersion: null,
  enabled: false,
  candidate: candidate("1.0.0"),
  blocked: null,
  revoked: null,
  ...more,
});

const REVOKED_REASON = loc("把选中的文字发到了别的网站", "Sent the selection to another site");

export const marketActions = {
  calls: [] as string[],
  available: true,
  list: [] as MarketCatalogAction[],
  failDetails: new Set<string>(),
};

export function seedMarketActions() {
  marketActions.calls.length = 0;
  marketActions.available = true;
  marketActions.failDetails.clear();
  marketActions.list = [
    action("@someone/gh-search", loc("用 GitHub 搜", "Search GitHub"), loc("拿选中的文字去 GitHub 搜代码", "Search GitHub code for the selection"), { keywords: ["code"] }),
    action("@fuyu/baidu", loc("用百度搜", "Search Baidu"), loc("拿选中的文字去百度搜", "Search Baidu for the selection"), {
      installed: "market", installedVersion: "1.0.0", enabled: true, latestVersion: "1.1.0", candidate: candidate("1.1.0", { fresh: true }),
    }),
    action("@someone/wiki", loc("查维基百科", "Look up Wikipedia"), loc("在维基百科里查选中的词", "Look the selection up on Wikipedia"), {
      installed: "market", installedVersion: "0.2.0", enabled: false, latestVersion: "0.2.0", candidate: null, revoked: { level: "disable", reasons: [REVOKED_REASON] },
    }),
    action("@someone/translate", loc("网页翻译", "Web translate"), loc("把选中的文字送去翻译网站", "Send the selection to a translation site"), { installed: "other", installedVersion: "1.0.0" }),
    action("@someone/future", loc("新版才能用", "Needs a newer Fuyu"), loc("要新版浮屿", "Needs a newer Fuyu"), { candidate: null, blocked: { reason: "engines", range: ">=9.0.0" } }),
  ];
}

const URLS: Record<string, string> = {
  "@someone/gh-search": "https://github.com/search?q={{prev|url}}",
  "@fuyu/baidu": "https://www.baidu.com/s?wd={{prev|url}}",
  "@someone/wiki": "https://zh.wikipedia.org/wiki/{{prev|url}}",
  "@someone/translate": "https://translate.example.com/?q={{prev|url}}",
  "@someone/future": "https://future.example.com/?q={{prev|url}}",
};

function detailsOf(item: MarketCatalogAction, version: string): MarketActionDetails {
  const domain = new URL(URLS[item.id].replace(/\{\{[^}]+\}\}/g, "x")).hostname;
  return {
    ...item,
    version,
    doc: doc(item.id, version, item.title, URLS[item.id]),
    summary: {
      id: item.id, kind: "market", risk: "low", input: "text", surfaces: ["selection", "clipboard"], domains: [domain], plugins: [], ai: false, commands: [], secrets: [],
      sentences: [loc(`打开 ${domain} 的网页`, `Opens a page on ${domain}`)],
    },
    warnings: [],
    versions: item.installedVersion && item.installedVersion !== item.latestVersion ? [
      { version: item.latestVersion, publishedAt: "2026-11-28T00:00:00Z", risk: "low", urgent: true },
      { version: item.installedVersion, publishedAt: "2026-11-01T00:00:00Z", risk: "low", urgent: false },
    ] : [{ version: item.latestVersion, publishedAt: "2026-11-18T00:00:00Z", risk: "low", urgent: false }],
  };
}

const find = (id: string) => {
  const found = marketActions.list.find((item) => item.id === id);
  if (!found) throw Object.assign(new Error(`Action ${id} is not in the market index`), { code: "not-found" });
  return found;
};
const replace = (id: string, patch: Partial<MarketCatalogAction>) => {
  marketActions.list = marketActions.list.map((item) => (item.id === id ? { ...item, ...patch } : item));
};

export const marketActionMethods = {
  actionDetails: ({ id, version }: { id: string; version?: string }) => {
    marketActions.calls.push(`details:${id}`);
    if (marketActions.failDetails.has(id)) throw Object.assign(new Error("network down"), { code: "network" });
    const item = find(id);
    return detailsOf(item, version ?? item.candidate?.version ?? item.installedVersion ?? item.latestVersion);
  },
  installAction: ({ id, version }: { id: string; version?: string }) => {
    marketActions.calls.push(`install:${id}@${version ?? ""}`);
    if (!marketActions.available) throw Object.assign(new Error("The actions plugin is not running"), { code: "actions-off" });
    const item = find(id);
    const installed = version ?? item.latestVersion;
    replace(id, { installed: "market", installedVersion: installed, enabled: true, candidate: null });
    return { id, version: installed, summary: detailsOf(item, installed).summary };
  },
  uninstallAction: ({ id }: { id: string }) => {
    marketActions.calls.push(`uninstall:${id}`);
    const item = find(id);
    replace(id, { installed: null, installedVersion: null, enabled: false, revoked: null, candidate: item.candidate ?? { version: item.latestVersion, risk: "low", publishedAt: "2026-11-18T00:00:00Z", fresh: false, warned: false, urgent: false } });
    return { id, removed: true };
  },
};
