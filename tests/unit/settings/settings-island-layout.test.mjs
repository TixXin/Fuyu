import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import test from "node:test";
import { BUILTIN_CATEGORIES } from "../../../src/features/plugin-kernel/settingsCategories.ts";
import { en, zhCN } from "../../../src/i18n/sections/settings/index.ts";
import { DEFAULT_SETTINGS } from "../../../src/lib/settings/settings.ts";
import { FEATURE_CARDS, ISLAND_HOME, ISLAND_REGIONS, TOP_TABS, alertsOf, cardOf, pagesOf, regionOf, tabOf } from "../../../src/windows/settings/island-first/groups.ts";
import { QUICK_ITEMS, quickItemsOn } from "../../../src/windows/settings/island-first/quickSettings.ts";
import { searchSettingsRows, wordVariants } from "../../../src/windows/settings/island-first/search.ts";
import { DEFAULT_SETTINGS_LAYOUT, SETTINGS_LAYOUTS, normalizeSettingsLayout } from "../../../src/windows/settings/island-first/storage.ts";
import { WIDE_SETTINGS_PAGES, pageWidthOf } from "../../../src/windows/settings/pageWidth.ts";

const searchIndex = JSON.parse(readFileSync(new URL("../../../src/windows/settings/searchIndex.json", import.meta.url), "utf8"));
const pages = BUILTIN_CATEGORIES.filter((item) => !("parent" in item)).map((item) => item.id);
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

test("the classic sidebar layout is the default and anything unknown falls back to it", () => {
  assert.equal(DEFAULT_SETTINGS_LAYOUT, "classic");
  assert.deepEqual([...SETTINGS_LAYOUTS], ["classic", "island"]);
  assert.equal(normalizeSettingsLayout("island"), "island");
  for (const value of [null, "", "a", 3]) assert.equal(normalizeSettingsLayout(value), "classic");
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
