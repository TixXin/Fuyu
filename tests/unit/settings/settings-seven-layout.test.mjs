import assert from "node:assert/strict";
import test from "node:test";
import { BUILTIN_CATEGORIES } from "../../../src/desktop/ui/features/plugin-kernel/settingsCategories.ts";
import { en, zhCN } from "../../../src/desktop/ui/i18n/sections/settings/layoutNav.ts";
import {
  firstEntryPage,
  firstModulePage,
  firstSegmentPage,
  SEVEN_ENTRIES,
  SEVEN_HOME,
  SEVEN_MODULES,
  sevenModuleLabel,
  sevenPages,
  sevenPlaceOf,
} from "../../../src/desktop/ui/windows/settings/seven/sevenNav.ts";
import { sevenModeFor } from "../../../src/desktop/ui/windows/settings/seven/sevenMode.ts";

test("every built-in settings page appears exactly once in the seven-entry layout", () => {
  const placed = sevenPages();
  const builtin = BUILTIN_CATEGORIES.map((item) => item.id);
  const builtinSet = new Set(builtin);
  const placedSet = new Set(placed);

  assert.equal(placedSet.size, placed.length, "no page appears twice in sevenNav.ts");
  assert.deepEqual(
    builtin.filter((id) => !placedSet.has(id)),
    [],
    "every built-in settings page must be placed in sevenNav.ts",
  );
  assert.deepEqual(
    placed.filter((id) => !builtinSet.has(id)),
    [],
    "sevenNav.ts must only list real built-in settings pages",
  );
});

test("sevenPlaceOf finds every built-in page and classifies overview/changed and modules", () => {
  for (const item of BUILTIN_CATEGORIES) {
    const place = sevenPlaceOf(item.id);
    assert.ok(place, `${item.id} must resolve to a place`);
  }

  const overview = sevenPlaceOf("overview");
  assert.equal(overview?.entry.id, "overview");
  assert.equal(overview?.segment, null);
  assert.equal(overview?.module, null);
  assert.equal(overview?.subPage, false);

  const changed = sevenPlaceOf("changed");
  assert.equal(changed?.entry.id, "overview");
  assert.equal(changed?.segment, null);
  assert.equal(changed?.module, null);
  assert.equal(changed?.subPage, true);

  const musicLyrics = sevenPlaceOf("musicLyrics");
  assert.equal(musicLyrics?.entry.id, "modules");
  assert.equal(musicLyrics?.segment?.id, "modulesMine");
  assert.equal(musicLyrics?.module?.id, "music");

  const plugins = sevenPlaceOf("pluginsV3");
  assert.equal(plugins?.entry.id, "modules");
  assert.equal(plugins?.segment?.id, "modulesMine");
  assert.equal(plugins?.module?.id, "installed");

  const diag = sevenPlaceOf("pluginDiagnostics");
  assert.equal(diag?.entry.id, "system");
  assert.equal(diag?.segment?.id, "systemDiag");

  const about = sevenPlaceOf("aboutHelp");
  assert.equal(about?.entry.id, "about");
  assert.equal(about?.entry.footer, true);

  assert.equal(sevenPlaceOf("@someone/plugin:page"), null);
  assert.equal(sevenPlaceOf(SEVEN_HOME)?.entry.id, "overview");
});

test("entries, segments and modules open on their first usable page", () => {
  const overview = SEVEN_ENTRIES.find((item) => item.id === "overview");
  assert.equal(firstEntryPage(overview, () => true), "overview");
  assert.equal(firstEntryPage(overview, (page) => page !== "overview"), null);

  const modules = SEVEN_ENTRIES.find((item) => item.id === "modules");
  const mine = modules.segments.find((seg) => seg.id === "modulesMine");
  const music = SEVEN_MODULES.find((mod) => mod.id === "music");

  assert.equal(firstModulePage(music, () => true), "music");
  assert.equal(firstModulePage(music, (page) => page !== "music"), "musicLyrics");
  assert.equal(firstModulePage(music, () => false), null);
  assert.equal(firstSegmentPage(mine, (page) => page !== "todos" && page !== "todosArchive"), "calendar");
  assert.equal(firstEntryPage(modules, (page) => !mine.modules.some((mod) => mod.pages.includes(page))), "pluginMarket");
});

test("every entry, segment and module has a label in both languages", () => {
  for (const text of [zhCN, en]) {
    for (const entry of SEVEN_ENTRIES) {
      assert.ok(text.seven.entries[entry.id], entry.id);
      for (const segment of entry.segments ?? []) {
        assert.ok(text.seven.segments[segment.id], segment.id);
        for (const mod of segment.modules ?? []) {
          assert.ok(sevenModuleLabel(mod, text), mod.id);
        }
      }
    }
  }
});

test("sevenModeFor switches between wide, compact and narrow at 940 and 760", () => {
  assert.equal(sevenModeFor(1080), "wide");
  assert.equal(sevenModeFor(940), "wide");
  assert.equal(sevenModeFor(939), "compact");
  assert.equal(sevenModeFor(760), "compact");
  assert.equal(sevenModeFor(759), "narrow");
  assert.equal(sevenModeFor(680), "narrow");
});
