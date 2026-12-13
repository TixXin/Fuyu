import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import test from "node:test";
import { storedMenuBarPlacement, storedTopEdgeLayoutVersion } from "../../../src/desktop/ui/lib/settings/normalizeLayoutSettings.ts";
import { DEFAULT_SETTINGS, normalizeSettings, withLayoutFrom, withPresetFrom } from "../../../src/desktop/ui/lib/settings/settings.ts";
import { buildTheme, parseTheme } from "../../../src/desktop/ui/lib/theme/theme.ts";
import { islandFormLayout } from "../../../src/desktop/ui/windows/island/islandForm.ts";
import { searchSettingsRows, visibleSearchEntries } from "../../../src/desktop/ui/windows/settings/settingsSearch.ts";

const searchIndex = JSON.parse(readFileSync(new URL("../../../src/desktop/ui/windows/settings/searchIndex.json", import.meta.url), "utf8"));
const whatsNewIndex = JSON.parse(readFileSync(new URL("../../../src/desktop/ui/windows/settings/whatsNewIndex.json", import.meta.url), "utf8"));
const syncWhitelist = JSON.parse(readFileSync(new URL("../../../src/desktop/tauri/crates/fuyu-kernel/src/sync/settings_whitelist.json", import.meta.url), "utf8"));

test("Windows defaults to staying below top bars and migrates unchosen v1 defaults", () => {
  assert.equal(DEFAULT_SETTINGS.menuBarPlacement, "below");
  assert.equal(normalizeSettings({}).menuBarPlacement, "below");
  assert.equal(normalizeSettings({ topEdgeLayoutVersion: 1, menuBarPlacement: "notch" }).menuBarPlacement, "below");
  assert.deepEqual(islandFormLayout(DEFAULT_SETTINGS), {
    marginY: 0,
    underMenuBar: true,
    fitNotch: false,
    autoForm: false,
  });
});

test("Windows keeps an explicit over-top-bar choice once saved under layout v2", () => {
  const chosen = normalizeSettings({ topEdgeLayoutVersion: 2, menuBarPlacement: "notch" });
  assert.equal(chosen.menuBarPlacement, "notch");
  assert.equal(chosen.topEdgeLayoutVersion, 2);
  assert.deepEqual(islandFormLayout(chosen), {
    marginY: 0,
    underMenuBar: false,
    fitNotch: false,
    autoForm: false,
  });
});

test("macOS keeps over-menu-bar defaults and layout v1 so cross-platform backups stay safe on Windows", () => {
  assert.equal(storedTopEdgeLayoutVersion(true), 1);
  assert.equal(storedTopEdgeLayoutVersion(false), 2);
  assert.equal(storedMenuBarPlacement(null, true), "notch");
  assert.equal(storedMenuBarPlacement({}, true), "notch");
  assert.equal(storedMenuBarPlacement({ topEdgeLayoutVersion: 1, menuBarPlacement: "notch" }, true), "notch");
  assert.equal(storedMenuBarPlacement({ topEdgeLayoutVersion: 1, menuBarPlacement: "below" }, true), "below");
  assert.equal(storedMenuBarPlacement({ menuBarPlacement: "over" }, true), "notch");
  assert.equal(storedMenuBarPlacement({ menuBarPlacement: "middle" }, true), "notch");
  const macSaved = { ...DEFAULT_SETTINGS, topEdgeLayoutVersion: storedTopEdgeLayoutVersion(true), menuBarPlacement: storedMenuBarPlacement({}, true) };
  assert.equal(normalizeSettings(macSaved).menuBarPlacement, "below");
  assert.equal(syncWhitelist.keys["fuyu-settings"].fields.menuBarPlacement, "local");
  assert.equal(syncWhitelist.keys["fuyu-settings"].fields.topEdgeLayoutVersion, "local");
  const macExplicit = { ...DEFAULT_SETTINGS, topEdgeLayoutVersion: 2, menuBarPlacement: "notch" };
  assert.equal(withPresetFrom(DEFAULT_SETTINGS, { id: "mac", name: "Mac", settings: macExplicit, createdAt: 1, isDefault: false }).menuBarPlacement, "below");
  assert.equal(withLayoutFrom(DEFAULT_SETTINGS, macExplicit).menuBarPlacement, "below");
  const exported = JSON.stringify(buildTheme("Mac", macExplicit, new Date("2026-12-05T00:00:00Z")));
  const imported = parseTheme(exported, DEFAULT_SETTINGS);
  assert.ok(!("problem" in imported));
  assert.equal(imported.settings.menuBarPlacement, "below");
});

test("settings search only exposes Top bar on Windows displays with a top inset and never tags Whats New", () => {
  const locales = ["zh-CN", "en"];
  const withInset = visibleSearchEntries(searchIndex.entries, { mac: false, topInset: true });
  const zhHits = searchSettingsRows("压在顶部栏上", withInset, "zh-CN", locales, () => "外观");
  assert.ok(zhHits.some((hit) => hit.page === "appearance" && hit.text.title === "顶部栏"));
  const enHits = searchSettingsRows("Over the top bar", withInset, "en", locales, () => "Appearance");
  assert.ok(enHits.some((hit) => hit.page === "appearance" && hit.text.title === "Top bar"));
  const withoutInset = visibleSearchEntries(searchIndex.entries, { mac: false, topInset: false });
  assert.equal(searchSettingsRows("顶部栏", withoutInset, "zh-CN", locales, () => "外观").some((hit) => hit.text.title === "顶部栏"), false);
  assert.equal(searchSettingsRows("压在顶部栏上", withoutInset, "zh-CN", locales, () => "外观").some((hit) => hit.text.title === "顶部栏"), false);
  const onMac = visibleSearchEntries(searchIndex.entries, { mac: true, topInset: true });
  assert.equal(searchSettingsRows("Top bar", onMac, "en", locales, () => "Appearance").some((hit) => hit.text.title === "Top bar"), false);
  assert.equal(whatsNewIndex.entries.some((entry) => entry["zh-CN"]?.title === "顶部栏"), false);
});
