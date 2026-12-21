import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import test from "node:test";
import { BUILTIN_CATEGORIES } from "../../../src/desktop/ui/features/plugin-kernel/settingsCategories.ts";
import { en, zhCN } from "../../../src/desktop/ui/i18n/sections/settings/index.ts";
import { DEFAULT_SETTINGS } from "../../../src/desktop/ui/lib/settings/settings.ts";
import { FEATURE_CARDS, ISLAND_HOME, ISLAND_REGIONS, TOP_TABS, alertsOf, cardOf, pagesOf, regionOf, tabOf } from "../../../src/desktop/ui/windows/settings/island-first/groups.ts";
import { QUICK_ITEMS, quickItemsOn } from "../../../src/desktop/ui/windows/settings/island-first/quickSettings.ts";
import { searchSettingsRows } from "../../../src/desktop/ui/windows/settings/island-first/search.ts";
import { wordVariants } from "../../../src/desktop/ui/windows/settings/searchMatch.ts";
import { DEFAULT_SETTINGS_LAYOUT, SETTINGS_LAYOUTS, isValidSettingsLayoutId, normalizeSettingsLayout } from "../../../src/desktop/ui/windows/settings/island-first/storage.ts";
import { isEscapeLayoutShortcut, layoutDefaultSize, layoutIdOf, resolveActiveLayout, shouldWaitForExternalLayout } from "../../../src/desktop/ui/windows/settings/layoutModel.ts";
import { WIDE_SETTINGS_PAGES, pageWidthOf } from "../../../src/desktop/ui/windows/settings/pageWidth.ts";

const searchIndex = JSON.parse(readFileSync(new URL("../../../src/desktop/ui/windows/settings/searchIndex.json", import.meta.url), "utf8"));
const pages = BUILTIN_CATEGORIES.map((item) => item.id);
const norm = (text) => text.normalize("NFKC").toLowerCase().replace(/[\s\p{P}\p{S}]+/gu, "");

test("every settings page sits under exactly one top tab, and that tab lists it", () => {
  const listed = TOP_TABS.flatMap((tab) => pagesOf(tab));
  assert.deepEqual(pages.filter((page) => !listed.includes(page)), [], "pages no tab reaches");
  assert.deepEqual(listed.filter((page) => !pages.includes(page)), [], "tabs name unknown pages");
  assert.equal(new Set(listed).size, listed.length, "a page is listed twice");
  for (const page of pages) assert.ok(pagesOf(tabOf(page)).includes(page), `${page} opens a tab that does not list it`);
  assert.equal(tabOf(ISLAND_HOME), "island");
});

test("map regions and feature cards point at their own pages", () => {
  for (const region of ISLAND_REGIONS) for (const page of region.pages) assert.equal(regionOf(page), region.id);
  for (const card of FEATURE_CARDS) {
    for (const page of card.pages) assert.equal(cardOf(page), card);
    const alerts = alertsOf(card);
    if (alerts) assert.equal(tabOf(alerts), "notify", `${card.feature} reminders live under 通知`);
  }
});

test("the classic sidebar layout is the default, external namespaced ids are accepted, and invalid values fall back", () => {
  assert.equal(DEFAULT_SETTINGS_LAYOUT, "classic");
  assert.deepEqual([...SETTINGS_LAYOUTS], ["classic", "island", "fuyu:columns", "fuyu:seven"]);
  assert.equal(normalizeSettingsLayout("island"), "island");
  assert.equal(normalizeSettingsLayout("@ann/command:grid"), "@ann/command:grid");
  assert.equal(isValidSettingsLayoutId("@ann/command:grid_1.0"), true);
  for (const value of [null, "", "a", "../bad", "a:b:c", "HasUpper:x", 3]) {
    assert.equal(normalizeSettingsLayout(value), "classic");
  }
});

test("settings layout resolver handles external ids, cold-start wait, crash/safe-mode fallback, and escape shortcut", () => {
  const classic = { id: "classic", owner: "builtin", external: false };
  const island = { id: "island", owner: "builtin", external: false };
  const plugin = { id: "deck", owner: "@ann/deck", external: true, defaultSize: { width: 1060.4, height: 740.2 } };
  assert.equal(layoutIdOf(classic), "classic");
  assert.equal(layoutIdOf(plugin), "@ann/deck:deck");
  assert.deepEqual(layoutDefaultSize(plugin), { width: 1060, height: 740 });
  assert.equal(layoutDefaultSize({ defaultSize: { width: -1, height: 700 } }), undefined);

  assert.equal(shouldWaitForExternalLayout("classic", [classic, island]), false);
  assert.equal(shouldWaitForExternalLayout("@ann/deck:deck", [classic, island]), true);
  assert.equal(shouldWaitForExternalLayout("@ann/deck:deck", [classic, island], { timedOut: true }), false);
  assert.equal(shouldWaitForExternalLayout("@ann/deck:deck", [classic, island], { safeMode: true }), false);
  assert.equal(shouldWaitForExternalLayout("@ann/deck:deck", [classic, island, plugin]), false);

  assert.equal(resolveActiveLayout("@ann/deck:deck", [classic, island, plugin]).activeId, "@ann/deck:deck");
  assert.equal(resolveActiveLayout("@ann/deck:deck", [classic, island, plugin], { safeMode: true }).fallbackReason, "safe-mode");
  assert.equal(resolveActiveLayout("@ann/deck:deck", [classic, island, plugin], { failedIds: new Set(["@ann/deck:deck"]) }).fallbackReason, "crashed");
  assert.equal(resolveActiveLayout("@ann/deck:deck", [classic, island]).fallbackReason, "missing");

  assert.equal(isEscapeLayoutShortcut({ key: "L", metaKey: true, ctrlKey: false, shiftKey: true, altKey: false }), true);
  assert.equal(isEscapeLayoutShortcut({ key: "l", metaKey: false, ctrlKey: true, shiftKey: true, altKey: false }), true);
  assert.equal(isEscapeLayoutShortcut({ key: "l", metaKey: true, ctrlKey: false, shiftKey: false, altKey: false }), false);
  assert.equal(isEscapeLayoutShortcut({ key: "l", metaKey: true, ctrlKey: false, shiftKey: true, altKey: true }), false);
});

test("every quick setting on a card is a real row on the page it names, in both languages", () => {
  const keys = QUICK_ITEMS.map((item) => item.key);
  assert.equal(new Set(keys).size, keys.length);
  for (const item of QUICK_ITEMS) {
    assert.ok(item.key in DEFAULT_SETTINGS, item.key);
    assert.ok(cardOf(item.page), `${item.key} is on ${item.page}, which has no feature card`);
    if (item.kind === "choice") assert.ok(item.options.some((option) => option.value === String(DEFAULT_SETTINGS[item.key])), `${item.key} default is not an option`);
    for (const [locale, text] of [["zh-CN", zhCN], ["en", en]]) {
      const title = norm(item.title(text));
      assert.ok(searchIndex.entries.some((entry) => entry.page === item.page && norm(entry[locale].title) === title), `${item.key} has no row titled "${item.title(text)}" on ${item.page} (${locale})`);
    }
  }
  assert.deepEqual(quickItemsOn(["calendar"]), []);
});

test("search finds rows through synonyms and pinyin initials", () => {
  const entries = searchIndex.entries;
  assert.ok(wordVariants("透明").includes("不透明度"));
  assert.ok(searchSettingsRows("透明", entries, "zh-CN", ["zh-CN", "en"], null).some((hit) => hit.title.includes("不透明度")));
  const initials = (text) => ({ full: "", initials: text === "开机自启动" ? "kjzqd" : "" });
  assert.ok(searchSettingsRows("kjzq", entries, "zh-CN", ["zh-CN", "en"], initials).some((hit) => hit.title === "开机自启动" && hit.page === "general"));
  assert.deepEqual(searchSettingsRows("  ", entries, "zh-CN", ["zh-CN"], null), []);
});

test("settings page width tiers only name real categories and classify gallery vs form pages", () => {
  const allIds = new Set(BUILTIN_CATEGORIES.map((item) => item.id));
  for (const id of WIDE_SETTINGS_PAGES) {
    assert.ok(allIds.has(id), `unknown wide settings page: ${id}`);
    assert.equal(pageWidthOf(id), "wide");
  }
  for (const id of ["pluginMarket", "pluginsV3", "pluginSettings", "pluginDiagnostics", "overview", "sideDocks"]) {
    assert.equal(pageWidthOf(id), "wide");
  }
  for (const id of ["general", "todos", "translation", "about"]) {
    assert.equal(pageWidthOf(id), "standard");
  }
});
