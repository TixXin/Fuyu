import assert from "node:assert/strict";
import test from "node:test";
import { BUILTIN_CATEGORIES } from "../../../src/desktop/ui/features/plugin-kernel/settingsCategories.ts";
import { COLUMNS_AREAS, COLUMNS_HOME, COLUMNS_SKIPPED, columnsLeaves, columnsPages, columnsPlaceOf, firstAreaPage, firstOpenPage } from "../../../src/desktop/ui/windows/settings/columns/columnsNav.ts";
import { columnsModeFor } from "../../../src/desktop/ui/windows/settings/columns/columnsMode.ts";
import { shownStackPages } from "../../../src/desktop/ui/windows/settings/stack/stackPages.ts";
import { en, zhCN } from "../../../src/desktop/ui/i18n/sections/settings/layoutNav.ts";

test("every built-in settings page has one place in the three-column layout", () => {
  const placed = columnsPages();
  assert.equal(new Set(placed).size, placed.length, "no page sits under two entries");
  const known = new Set([...placed, ...COLUMNS_SKIPPED]);
  const missing = BUILTIN_CATEGORIES.map((item) => item.id).filter((id) => !known.has(id));
  assert.deepEqual(missing, [], "a new settings page must be given a place in columnsNav.ts");
  const builtin = new Set(BUILTIN_CATEGORIES.map((item) => item.id));
  assert.deepEqual(placed.filter((id) => !builtin.has(id)), [], "the layout lists no page that does not exist");
  for (const skipped of COLUMNS_SKIPPED) assert.equal(columnsPlaceOf(skipped), null);
});

test("a page resolves to its area and entry, and the layout opens on a real page", () => {
  assert.equal(columnsPlaceOf("musicLyrics")?.area.id, "features");
  assert.equal(columnsPlaceOf("musicLyrics")?.leaf.id, "music");
  assert.equal(columnsPlaceOf("agentPush")?.area.id, "notify");
  assert.equal(columnsPlaceOf("pluginDiagnostics")?.area.id, "about");
  assert.equal(columnsPlaceOf("@someone/plugin:page"), null);
  assert.equal(columnsPlaceOf(COLUMNS_HOME)?.area.id, COLUMNS_AREAS[0].id);
});

test("an area or entry opens on its first usable page", () => {
  const features = COLUMNS_AREAS.find((area) => area.id === "features");
  const music = columnsLeaves(features).find((leaf) => leaf.id === "music");
  assert.equal(firstOpenPage(music, () => true), "music");
  assert.equal(firstOpenPage(music, (page) => page !== "music"), "musicLyrics");
  assert.equal(firstOpenPage(music, () => false), null);
  assert.equal(firstAreaPage(features, (page) => page !== "todos" && page !== "todosArchive"), "calendar");
});

test("every area, section and entry has a name in both languages", () => {
  for (const text of [zhCN, en]) {
    for (const area of COLUMNS_AREAS) {
      assert.ok(text.columns.areas[area.id]);
      for (const section of area.sections) {
        if (section.id) assert.ok(text.columns.sections[section.id]);
        for (const leaf of section.leaves) assert.ok(text.columns.leaves[leaf.id], leaf.id);
      }
    }
  }
});

test("pages of a switched-off feature collapse into one notice when stacked", () => {
  const off = new Set(["music", "musicLyrics", "musicLyricsStyle"]);
  const owner = (page) => (page.startsWith("music") ? "music" : undefined);
  assert.deepEqual(shownStackPages(["music", "musicLyrics", "musicLyricsStyle"], (page) => off.has(page), owner), ["music"]);
  assert.deepEqual(shownStackPages(["todos", "todosArchive"], () => false, owner), ["todos", "todosArchive"]);
  assert.deepEqual(shownStackPages(["agents", "music", "musicLyrics"], (page) => off.has(page), owner), ["agents", "music"]);
});

test("the layout folds its columns as the window narrows", () => {
  assert.equal(columnsModeFor(1120), "wide");
  assert.equal(columnsModeFor(900), "compact");
  assert.equal(columnsModeFor(680), "narrow");
});
