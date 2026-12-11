import assert from "node:assert/strict";
import { test } from "node:test";
import {
  buildFallbackRows,
  buildWebSearchUrl,
  canPinAsFallback,
  DEFAULT_FALLBACKS,
  entryFallbackKey,
  FALLBACKS_VERSION,
  fallbackKey,
  isValidUrlTemplate,
  MAX_FALLBACKS,
  normalizeSearchFallbacks,
  removeFallback,
  toggleEntryFallback,
} from "../../../src/desktop/ui/features/search/fallbacks.ts";
import { MARKET_SOURCE, parseMarketItemId } from "../../../src/desktop/ui/features/search/marketTarget.ts";
import { marketItems, marketSource } from "../../../src/desktop/ui/features/search/host/marketSource.mjs";
import { createSearchRegistry } from "../../../src/desktop/ui/features/search/host/registry.mjs";
import { requestSettingsFocus, SETTINGS_FOCUS_STORAGE_KEY, takeFocusRequest } from "../../../src/desktop/ui/windows/settings/storage.ts";

const LABELS = {
  webTitle: (query) => `网页搜索「${query}」`,
  webSubtitle: "在浏览器打开搜索结果",
  askTitle: (query) => `交给岛上快问「${query}」`,
  askSubtitle: "直接发给快问回答",
  marketTitle: (query) => `在插件市场搜「${query}」`,
  marketSubtitle: "打开插件市场查找插件",
  customSubtitle: (query) => `使用「${query}」执行`,
  badge: "兜底",
};

test("default fallbacks and normalization validate versions, dedupe items, reject unsafe URLs, and respect explicit empty lists", () => {
  assert.deepEqual(normalizeSearchFallbacks(null), DEFAULT_FALLBACKS);
  assert.deepEqual(normalizeSearchFallbacks({ version: 99, items: [] }), DEFAULT_FALLBACKS);
  assert.deepEqual(normalizeSearchFallbacks({ version: FALLBACKS_VERSION, items: [] }), []);

  const normalized = normalizeSearchFallbacks({
    version: FALLBACKS_VERSION,
    items: [
      { kind: "builtin", id: "web" },
      { kind: "builtin", id: "web" },
      { kind: "builtin", id: "unknown" },
      { kind: "entry", source: "actions", id: "gh", title: "GitHub Search", icon: "globe" },
      { kind: "entry", source: MARKET_SOURCE, id: "home", title: "Plugin Market" },
      { kind: "url", id: "docs", title: "MDN", urlTemplate: "https://developer.mozilla.org/search?q={{query}}" },
      { kind: "url", id: "evil", title: "Evil", urlTemplate: "javascript:alert(1)" },
    ],
  });
  assert.deepEqual(normalized, [
    { kind: "builtin", id: "web" },
    { kind: "entry", source: "actions", id: "gh", title: "GitHub Search", icon: "globe" },
    { kind: "url", id: "docs", title: "MDN", urlTemplate: "https://developer.mozilla.org/search?q={{query}}" },
  ]);

  const overflow = Array.from({ length: MAX_FALLBACKS + 5 }, (_, index) => ({
    kind: "entry",
    source: "actions",
    id: `a-${index}`,
    title: `Action ${index}`,
  }));
  assert.equal(normalizeSearchFallbacks({ version: FALLBACKS_VERSION, items: overflow }).length, MAX_FALLBACKS);
});

test("URL template validation and query encoding build safe search links", () => {
  assert.equal(isValidUrlTemplate("https://www.bing.com/search?q={{query}}"), true);
  assert.equal(isValidUrlTemplate("http://localhost:3000/find?k={query}"), true);
  assert.equal(isValidUrlTemplate("javascript:alert(1)"), false);
  assert.equal(isValidUrlTemplate("file:///etc/passwd"), false);

  assert.equal(buildWebSearchUrl("浮屿 插件"), "https://www.bing.com/search?q=%E6%B5%AE%E5%B1%BF%20%E6%8F%92%E4%BB%B6");
  assert.equal(
    buildWebSearchUrl("a&b=1", "https://github.com/search?q={query}&type=code"),
    "https://github.com/search?q=a%26b%3D1&type=code",
  );
  assert.equal(buildWebSearchUrl("rust", "javascript:alert(1)"), "https://www.bing.com/search?q=rust");
});

test("entries can be toggled into and removed from fallbacks while market entries are skipped", () => {
  const entry = { source: "actions", id: "local/gh", title: "用 GitHub 搜", subtitle: "在 GitHub 上搜代码", icon: "globe" };
  assert.equal(canPinAsFallback(entry), true);
  assert.equal(canPinAsFallback({ source: MARKET_SOURCE, id: "home" }), false);

  const added = toggleEntryFallback(DEFAULT_FALLBACKS, entry);
  assert.equal(added.added, true);
  assert.equal(added.items.length, DEFAULT_FALLBACKS.length + 1);
  assert.equal(fallbackKey(added.items.at(-1)), entryFallbackKey("actions", "local/gh"));

  const removed = toggleEntryFallback(added.items, entry);
  assert.equal(removed.added, false);
  assert.deepEqual(removed.items, DEFAULT_FALLBACKS);

  const withoutWeb = removeFallback(DEFAULT_FALLBACKS, "builtin:web");
  assert.deepEqual(withoutWeb.map(fallbackKey), ["builtin:ask", "builtin:market"]);
});

test("buildFallbackRows formats builtin and custom fallback rows and hides on blank input", () => {
  assert.deepEqual(buildFallbackRows("   ", DEFAULT_FALLBACKS, LABELS), []);
  const rows = buildFallbackRows(
    "tauri",
    [...DEFAULT_FALLBACKS, { kind: "entry", source: "actions", id: "gh", title: "用 GitHub 搜", icon: "globe" }],
    LABELS,
  );
  assert.deepEqual(
    rows.map((row) => [row.key, row.title, row.icon]),
    [
      ["builtin:web", "网页搜索「tauri」", "globe"],
      ["builtin:ask", "交给岛上快问「tauri」", "wand"],
      ["builtin:market", "在插件市场搜「tauri」", "store"],
      [entryFallbackKey("actions", "gh"), "用 GitHub 搜", "globe"],
    ],
  );
});

test("market search source lists home, categories, and non-revoked plugins, and targets parse cleanly", async () => {
  const snapshot = {
    plugins: [
      {
        name: "@fuyu/stock",
        displayName: { "zh-CN": "自选股", en: "Stocks" },
        description: { "zh-CN": "在岛上看自选股", en: "Watchlist on the island" },
        categories: ["information"],
        keywords: ["股票", "A股"],
        installedVersion: "1.4.0",
        revoked: false,
      },
      {
        name: "@bad/revoked",
        displayName: { "zh-CN": "已下架", en: "Revoked" },
        description: { "zh-CN": "不应出现", en: "Should not appear" },
        categories: ["utilities"],
        installedVersion: null,
        revoked: true,
      },
    ],
    actions: [{ id: "act-1" }],
  };

  const zhItems = marketItems(snapshot, "zh-CN");
  assert.equal(zhItems[0].id, "home");
  assert.equal(zhItems[0].title, "插件市场");
  const infoCategory = zhItems.find((item) => item.id === "category:information");
  assert.equal(infoCategory.title, "插件市场 · 资讯");
  assert.equal(infoCategory.subtitle, "1 个插件");
  assert.ok(zhItems.some((item) => item.id === "category:actions"));
  const stockItem = zhItems.find((item) => item.id === "plugin:@fuyu/stock");
  assert.equal(stockItem.title, "自选股");
  assert.ok(stockItem.subtitle.startsWith("已安装 · "));
  assert.ok(!zhItems.some((item) => item.id === "plugin:@bad/revoked"));

  const enItems = marketItems(snapshot, "en");
  assert.equal(enItems.find((item) => item.id === "category:developer").title, "Market · Developer");

  assert.deepEqual(parseMarketItemId("home"), {});
  assert.deepEqual(parseMarketItemId("category:developer"), { category: "developer" });
  assert.deepEqual(parseMarketItemId("plugin:@fuyu/stock"), { detail: "@fuyu/stock" });
  assert.equal(parseMarketItemId("other:x"), null);

  const schedule = (callback, ms) => {
    const timer = setTimeout(callback, ms);
    return () => clearTimeout(timer);
  };
  const registry = createSearchRegistry({ schedule });
  registry.register(marketSource({ catalog: async () => snapshot }));
  const catalog = await registry.catalog({ locale: "zh-CN" });
  assert.ok(catalog.sources.some((source) => source.id === MARKET_SOURCE && source.keyword === "m"));
  assert.ok(catalog.items.some((item) => item.source === MARKET_SOURCE && item.id === "plugin:@fuyu/stock"));
});

test("settings focus handoff preserves plugin market query, detail and category targets", () => {
  const store = new Map();
  const prevWindow = globalThis.window;
  globalThis.window = {
    localStorage: {
      getItem: (key) => (store.has(key) ? store.get(key) : null),
      setItem: (key, value) => void store.set(key, String(value)),
      removeItem: (key) => void store.delete(key),
    },
  };
  try {
    requestSettingsFocus("pluginMarket", undefined, undefined, undefined, { query: "stock", category: "information", detail: "@fuyu/stock" });
    assert.ok(store.has(SETTINGS_FOCUS_STORAGE_KEY));
    const taken = takeFocusRequest();
    assert.deepEqual(taken, {
      section: "pluginMarket",
      plugin: null,
      tab: null,
      bundle: null,
      marketQuery: "stock",
      marketDetail: "@fuyu/stock",
      marketCategory: "information",
      marketBundles: null,
    });
    assert.equal(takeFocusRequest(), null);

    requestSettingsFocus("general", undefined, undefined, undefined, { query: "ignored" });
    const other = takeFocusRequest();
    assert.deepEqual([other?.section, other?.marketQuery, other?.marketDetail, other?.marketCategory], ["general", null, null, null]);
  } finally {
    if (prevWindow === undefined) delete globalThis.window;
    else globalThis.window = prevWindow;
  }
});
