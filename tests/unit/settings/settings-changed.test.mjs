import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import test from "node:test";
import { en, zhCN } from "../../../src/desktop/ui/i18n/sections/settings/index.ts";
import { DEFAULT_SETTINGS } from "../../../src/desktop/ui/lib/settings/settingsDefaults.ts";
import { changedFields, defaultText, touchedFields, withDefaults } from "../../../src/desktop/ui/windows/settings/changed/field.ts";
import { withRecent } from "../../../src/desktop/ui/windows/settings/changed/recentSettings.ts";
import { fieldAt, fieldOf, SETTING_FIELDS } from "../../../src/desktop/ui/windows/settings/changed/settingFields.ts";
import { spotTarget } from "../../../src/desktop/ui/windows/settings/islandSpots.ts";

const NOT_LISTED = {
  internal: ["topEdgeLayoutVersion", "agentAlertWaiting", "todoProjects", "appAutoTuck", "tuckScenesKept"],
  featureSwitches: ["todoEnabled", "musicEnabled", "agentStatusEnabled", "shelfEnabled", "translationEnabled", "screenshotEnabled", "calendarEnabled", "mailEnabled", "deviceUseIndicator", "levelPopup", "deviceAlerts"],
  setElsewhere: ["agentSessionSort", "agentSessionGroup", "agentHiddenProviders", "fuyuTabIcon", "lyricsIslandPriority"],
};

const index = JSON.parse(readFileSync(new URL("../../../src/desktop/ui/windows/settings/searchIndex.json", import.meta.url), "utf8")).entries;

test("every setting either has a row of its own or a reason to be left out", () => {
  const covered = SETTING_FIELDS.flatMap((item) => item.reset);
  assert.equal(new Set(covered).size, covered.length, "no setting belongs to two rows");
  const left = new Set(Object.values(NOT_LISTED).flat());
  assert.deepEqual(Object.keys(DEFAULT_SETTINGS).filter((key) => !covered.includes(key) && !left.has(key)), [], "map new settings in windows/settings/changed, or list them here with a reason");
  assert.deepEqual([...covered, ...left].filter((key) => !(key in DEFAULT_SETTINGS)), []);
});

test("a setting's page and title name a row that the search index knows", () => {
  for (const item of SETTING_FIELDS) {
    const rows = index.filter((row) => row.page === item.page && row["zh-CN"].title === item.title(zhCN) && row.en.title === item.title(en));
    assert.equal(rows.length, item.offIndex ? 0 : 1, `${item.key}: ${item.page} / ${item.title(zhCN)}`);
    assert.equal(fieldAt(zhCN, item.page, item.title(zhCN)), item);
  }
});

test("defaults are never reported as changed, and read as words", () => {
  assert.deepEqual(changedFields(SETTING_FIELDS, DEFAULT_SETTINGS), []);
  for (const s of [zhCN, en]) {
    for (const item of SETTING_FIELDS) {
      const text = defaultText(item, s);
      assert.ok(!/undefined|NaN|null|\[object/.test(text ?? ""), `${item.key}: ${text}`);
      if (item.choices) assert.ok(text, `${item.key} names its default choice`);
    }
  }
});

test("a row with several values counts once and resets all of them", () => {
  const dark = { ...DEFAULT_SETTINGS, lightBackgroundColor: "#123456", islandBackgroundColor: "#123456", autoTuck: true };
  const changed = changedFields(SETTING_FIELDS, dark);
  assert.deepEqual(changed.map((item) => item.key), ["darkBackgroundColor", "autoTuck"]);
  assert.deepEqual(withDefaults(dark, [changed[0]]), { ...DEFAULT_SETTINGS, autoTuck: true });
  assert.deepEqual(withDefaults(dark, changed), DEFAULT_SETTINGS);
  const mirrored = { ...DEFAULT_SETTINGS, islandBackgroundColor: "#ffffff" };
  assert.deepEqual(changedFields(SETTING_FIELDS, mirrored), [], "following the system's tone is not a change");
});

test("recent changes keep the latest five and skip a whole theme at once", () => {
  const [a, b, c, d, e, f] = ["autoTuck", "marginY", "opacity", "themeMode", "showTitle", "fontScale"].map(fieldOf);
  assert.deepEqual(withRecent([], [a]), [a]);
  assert.deepEqual(withRecent([b, c, d, e, f], [a]), [a, b, c, d, e]);
  assert.deepEqual(withRecent([a, b, c], [c]), [c, a, b]);
  const held = [a, b];
  assert.equal(withRecent(held, [a]), held, "dragging a slider does not rewrite the list");
  assert.equal(withRecent(held, [c, d, e, f]), held);
  assert.deepEqual(touchedFields(SETTING_FIELDS, DEFAULT_SETTINGS, { ...DEFAULT_SETTINGS, autoTuck: true, todoEnabled: false }), [a]);
});

test("every part of the island preview leads to a row that exists", () => {
  for (const s of [zhCN, en]) {
    for (const spot of Object.keys(s.appearance.preview.spots)) {
      const { page, title } = spotTarget(spot, s);
      assert.ok(index.some((row) => row.page === page && (spot === "tabs" ? title === undefined : row[s === en ? "en" : "zh-CN"].title === title)), `${spot}: ${page} / ${title}`);
    }
  }
});
