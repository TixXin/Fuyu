import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import test from "node:test";
import { storedMenuBarPlacement } from "../../src/lib/settings/normalizeLayoutSettings.ts";
import { DEFAULT_SETTINGS, normalizeSettings } from "../../src/lib/settings/settings.ts";
import { islandFormLayout } from "../../src/windows/island/islandForm.ts";
import { searchSettingsRows } from "../../src/windows/settings/settingsSearch.ts";

const searchIndex = JSON.parse(readFileSync(new URL("../../src/windows/settings/searchIndex.json", import.meta.url), "utf8"));
const whatsNewIndex = JSON.parse(readFileSync(new URL("../../src/windows/settings/whatsNewIndex.json", import.meta.url), "utf8"));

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

test("macOS keeps over-menu-bar defaults and existing choices across layout versions", () => {
  assert.equal(storedMenuBarPlacement(null, true), "notch");
  assert.equal(storedMenuBarPlacement({}, true), "notch");
  assert.equal(storedMenuBarPlacement({ topEdgeLayoutVersion: 1, menuBarPlacement: "notch" }, true), "notch");
  assert.equal(storedMenuBarPlacement({ topEdgeLayoutVersion: 1, menuBarPlacement: "below" }, true), "below");
  assert.equal(storedMenuBarPlacement({ menuBarPlacement: "over" }, true), "notch");
  assert.equal(storedMenuBarPlacement({ menuBarPlacement: "middle" }, true), "notch");
});

test("settings search indexes top bar placement in Chinese and English without tagging Whats New", () => {
  const locales = ["zh-CN", "en"];
  const zhHits = searchSettingsRows("压在顶部栏上", searchIndex.entries, "zh-CN", locales, () => "外观");
  assert.ok(zhHits.some((hit) => hit.page === "appearance" && hit.text.title === "顶部栏"));
  const enHits = searchSettingsRows("Over the top bar", searchIndex.entries, "en", locales, () => "Appearance");
  assert.ok(enHits.some((hit) => hit.page === "appearance" && hit.text.title === "Top bar"));
  assert.equal(whatsNewIndex.entries.some((entry) => entry["zh-CN"]?.title === "顶部栏"), false);
});
