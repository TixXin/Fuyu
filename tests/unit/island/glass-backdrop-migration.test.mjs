import assert from "node:assert/strict";
import test from "node:test";
import { DEFAULT_SETTINGS } from "../../../src/desktop/ui/lib/settings/settings.ts";
import {
  AGENT_LIGHT_JELLYFISH_MIGRATION_KEY,
  COLLAPSED_TEXT_DEFAULT_MIGRATION_KEY,
  GLASS_BACKDROP_DEFAULT_MIGRATION_KEY,
  PANEL_FADE_FLOOR_DEFAULT_MIGRATION_KEY,
  STORAGE_KEY,
  loadSettings,
} from "../../../src/desktop/ui/lib/settings/storage.ts";

function withStorage(entries, run) {
  const descriptor = Object.getOwnPropertyDescriptor(globalThis, "window");
  const values = new Map(entries);
  const writes = [];
  const localStorage = {
    getItem: (key) => values.get(key) ?? null,
    setItem: (key, value) => {
      writes.push(key);
      values.set(key, String(value));
    },
  };
  Object.defineProperty(globalThis, "window", { configurable: true, value: { localStorage, crypto: globalThis.crypto } });
  try {
    run(values, writes);
  } finally {
    if (descriptor) Object.defineProperty(globalThis, "window", descriptor);
    else delete globalThis.window;
  }
}

const doneCollapsed = [COLLAPSED_TEXT_DEFAULT_MIGRATION_KEY, "1"];
const doneLight = [AGENT_LIGHT_JELLYFISH_MIGRATION_KEY, "1"];
const doneFloor = [PANEL_FADE_FLOOR_DEFAULT_MIGRATION_KEY, "1"];

test("new installs default to live windows behind the glass and skip the migration", () => {
  assert.equal(DEFAULT_SETTINGS.glassBackdrop, "native");
  withStorage([], (values) => {
    assert.equal(loadSettings().glassBackdrop, "native");
    assert.equal(values.get(GLASS_BACKDROP_DEFAULT_MIGRATION_KEY), "1");
  });
});

test("a stored wallpaper backdrop moves to live windows once", () => {
  withStorage([doneCollapsed, [STORAGE_KEY, JSON.stringify({ glassBackdrop: "wallpaper", opacity: 70 })]], (values) => {
    const migrated = loadSettings();
    assert.equal(migrated.glassBackdrop, "native");
    assert.equal(migrated.opacity, 70);
    assert.equal(JSON.parse(values.get(STORAGE_KEY)).glassBackdrop, "native");
    assert.equal(values.get(GLASS_BACKDROP_DEFAULT_MIGRATION_KEY), "1");
  });
});

test("wallpaper picked after the migration is kept", () => {
  const stored = JSON.stringify({ glassBackdrop: "wallpaper" });
  withStorage([doneCollapsed, doneLight, doneFloor, [GLASS_BACKDROP_DEFAULT_MIGRATION_KEY, "1"], [STORAGE_KEY, stored]], (values, writes) => {
    assert.equal(loadSettings().glassBackdrop, "wallpaper");
    assert.equal(values.get(STORAGE_KEY), stored);
    assert.deepEqual(writes, []);
  });
});

test("other backdrops only get the marker, not a settings rewrite", () => {
  for (const glassBackdrop of ["none", "native"]) {
    const stored = JSON.stringify({ glassBackdrop });
    withStorage([doneCollapsed, doneLight, doneFloor, [STORAGE_KEY, stored]], (values, writes) => {
      assert.equal(loadSettings().glassBackdrop, glassBackdrop);
      assert.deepEqual(writes, [GLASS_BACKDROP_DEFAULT_MIGRATION_KEY]);
      assert.equal(values.get(STORAGE_KEY), stored);
    });
  }
});

test("both one-time migrations run together on an old settings blob", () => {
  withStorage([[STORAGE_KEY, JSON.stringify({ showCollapsedText: false, glassBackdrop: "wallpaper" })]], (values) => {
    const migrated = loadSettings();
    assert.equal(migrated.showCollapsedText, true);
    assert.equal(migrated.glassBackdrop, "native");
    assert.equal(values.get(COLLAPSED_TEXT_DEFAULT_MIGRATION_KEY), "1");
    assert.equal(values.get(GLASS_BACKDROP_DEFAULT_MIGRATION_KEY), "1");
  });
});

test("the settings note shows only when the island draws less than what was picked", async () => {
  const { glassFallbackNote } = await import("../../../src/desktop/ui/windows/settings/sections/glassFallbackNote.ts");
  assert.equal(glassFallbackNote("native", null), null);
  assert.equal(glassFallbackNote("native", { backdrop: "live" }), null);
  assert.deepEqual(glassFallbackNote("native", { backdrop: "wallpaper", reason: "no-d3d" }), { shown: "wallpaper", reason: "no-d3d" });
  assert.deepEqual(glassFallbackNote("native", { backdrop: "css", reason: "remote" }), { shown: "css", reason: "remote" });
  assert.deepEqual(glassFallbackNote("wallpaper", { backdrop: "css", reason: "no-wallpaper" }), { shown: "css", reason: "no-wallpaper" });
  assert.deepEqual(glassFallbackNote("wallpaper", { backdrop: "css", reason: "transparency-off" }), { shown: "css", reason: "transparency-off" });
  assert.equal(glassFallbackNote("wallpaper", { backdrop: "wallpaper", reason: "unsupported" }), null);
  assert.equal(glassFallbackNote("none", { backdrop: "css", reason: "transparency-off" }), null);
  assert.equal(glassFallbackNote("native", { backdrop: "off" }), null);
});
