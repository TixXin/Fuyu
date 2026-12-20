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

const earlierDone = [
  [COLLAPSED_TEXT_DEFAULT_MIGRATION_KEY, "1"],
  [GLASS_BACKDROP_DEFAULT_MIGRATION_KEY, "1"],
  [AGENT_LIGHT_JELLYFISH_MIGRATION_KEY, "1"],
];

test("the classic panel fade floor defaults to solid", () => {
  assert.equal(DEFAULT_SETTINGS.panelFadeFloor, 100);
  withStorage([], (values) => {
    assert.equal(loadSettings().panelFadeFloor, 100);
    assert.equal(values.get(PANEL_FADE_FLOOR_DEFAULT_MIGRATION_KEY), "1");
  });
});

test("the old 86% default floor moves to solid once, keeping the glass floor", () => {
  const stored = JSON.stringify({ uiSkin: "onyx", panelFade: true, panelFadeFloor: 86, panelFadeFloorGlass: 40 });
  withStorage([...earlierDone, [STORAGE_KEY, stored]], (values) => {
    const migrated = loadSettings();
    assert.equal(migrated.panelFadeFloor, 100);
    assert.equal(migrated.panelFadeFloorGlass, 40);
    assert.equal(JSON.parse(values.get(STORAGE_KEY)).panelFadeFloor, 100);
    assert.equal(values.get(PANEL_FADE_FLOOR_DEFAULT_MIGRATION_KEY), "1");
  });
});

test("a floor the user changed by hand is not migrated", () => {
  const stored = JSON.stringify({ panelFade: true, panelFadeFloor: 70 });
  withStorage([...earlierDone, [STORAGE_KEY, stored]], (values, writes) => {
    assert.equal(loadSettings().panelFadeFloor, 70);
    assert.ok(!writes.includes(STORAGE_KEY));
  });
});

test("86% picked after the migration is kept", () => {
  const stored = JSON.stringify({ panelFade: true, panelFadeFloor: 86 });
  withStorage([...earlierDone, [PANEL_FADE_FLOOR_DEFAULT_MIGRATION_KEY, "1"], [STORAGE_KEY, stored]], (values, writes) => {
    assert.equal(loadSettings().panelFadeFloor, 86);
    assert.ok(!writes.includes(STORAGE_KEY));
  });
});
