import assert from "node:assert/strict";
import test from "node:test";
import { registerBackupSwitches } from "../../../src/desktop/ui/lib/settings-backup/storage.ts";
import { ISLAND_PAGES_KEY, loadIslandPages, saveIslandPages } from "../../../src/desktop/ui/lib/settings/islandPages.ts";
import { SIDE_DOCKS_KEY, loadSideDocks, saveSideDocks } from "../../../src/desktop/ui/lib/settings/sideDocks.ts";
import { putBackDemoOriginal } from "../../../src/desktop/ui/windows/onboarding/demoOriginal.ts";
import { loadSettings } from "../../../src/desktop/ui/lib/settings/storage.ts";
import { runDirectorScene } from "../../../src/desktop/ui/windows/onboarding/directorDispatch.ts";
import { ALL_DIRECTOR_SCENES } from "../../../src/desktop/ui/windows/onboarding/directorScenes.ts";
import { ONBOARDING_ORIGINAL_STORAGE_KEY } from "../../../src/desktop/ui/windows/onboarding/storage.ts";

const SETTINGS_KEY = "fuyu-settings";
const POSITION_KEY = "fuyu-position";
const STALE_SWITCHES = { todoEnabled: false, musicEnabled: true, screenshotEnabled: false, mailEnabled: true };
const PLACE = JSON.stringify({ edge: "left", x: 0, y: 320 });

function afterInterruptedDemo(run) {
  const previous = Object.getOwnPropertyDescriptor(globalThis, "window");
  const store = new Map();
  const localStorage = {
    getItem: (key) => store.get(key) ?? null,
    setItem: (key, value) => void store.set(key, String(value)),
    removeItem: (key) => void store.delete(key),
  };
  Object.defineProperty(globalThis, "window", {
    configurable: true,
    value: { localStorage, __TAURI_INTERNALS__: { invoke: async () => undefined }, setTimeout: () => 1, clearTimeout() {}, dispatchEvent: () => true },
  });
  const switched = [];
  registerBackupSwitches({ snapshot: () => null, apply: (restored) => void switched.push(restored) });
  const settings = () => JSON.parse(store.get(SETTINGS_KEY));
  const setForm = (islandForm) => store.set(SETTINGS_KEY, JSON.stringify({ ...settings(), islandForm }));
  try {
    store.set(SETTINGS_KEY, JSON.stringify({ islandForm: "notch", opacity: 80, ...STALE_SWITCHES }));
    loadSettings();
    store.set(POSITION_KEY, PLACE);
    const docks = loadSideDocks();
    saveSideDocks({ ...docks, right: { ...docks.right, enabled: true, along: 0.3, lastPage: "todos" } });
    saveIslandPages({ order: ["music", "todos"], hidden: ["calendar"], placement: { todos: "right" } });
    const original = new Map(store);
    const state = {
      prepTimer: 0, expectedExpanded: null, lastCommandAt: 0, lastKind: "collapsed", virtualDocked: false,
      savedAnchor: null, savedSideDocks: null, wingsPreviewOpen: false, noticeSeq: 0,
    };
    const env = () => ({ islandForm: settings().islandForm, edge: "left", taskbarDocked: false, onSetIslandForm: setForm, notifyTitle: "", notifyBody: "", t: {} });
    const play = (id) => runDirectorScene(ALL_DIRECTOR_SCENES.find((scene) => scene.id === id), state, env, () => {});
    run({ store, original, settings, setForm, play, switched });
    assert.equal(store.has(ONBOARDING_ORIGINAL_STORAGE_KEY), false);
  } finally {
    registerBackupSwitches(null);
    if (previous) Object.defineProperty(globalThis, "window", previous);
    else delete globalThis.window;
  }
}

test("an interrupted demo is undone without touching the built-in features", () => {
  afterInterruptedDemo(({ store, original, settings, play, switched }) => {
    play("sideSplit");
    play("formPill");
    store.set(POSITION_KEY, JSON.stringify({ edge: "top", x: 900, y: 0 }));
    const docks = loadSideDocks();
    assert.ok(docks.left.enabled && docks.right.enabled);
    saveSideDocks({ ...docks, left: { ...docks.left, lastPage: "music" } });
    assert.equal(settings().islandForm, "pill");
    putBackDemoOriginal();
    assert.deepEqual(settings(), JSON.parse(original.get(SETTINGS_KEY)));
    for (const key of [POSITION_KEY, SIDE_DOCKS_KEY, ISLAND_PAGES_KEY]) assert.equal(store.get(key), original.get(key), key);
    assert.deepEqual(switched, []);
  });
});

test("a demo cut off between saving the pages and the side docks is undone", () => {
  afterInterruptedDemo(({ store, original, play }) => {
    play("sideSplit");
    store.set(SIDE_DOCKS_KEY, original.get(SIDE_DOCKS_KEY));
    assert.notEqual(store.get(ISLAND_PAGES_KEY), original.get(ISLAND_PAGES_KEY));
    putBackDemoOriginal();
    assert.equal(store.get(ISLAND_PAGES_KEY), original.get(ISLAND_PAGES_KEY));
  });
});

test("a layout the user changed after the demo stays", () => {
  afterInterruptedDemo(({ store, original, play }) => {
    play("formPill");
    play("sideSplit");
    const pages = loadIslandPages();
    saveIslandPages({ ...pages, hidden: [...pages.hidden, "music"] });
    const changed = [SIDE_DOCKS_KEY, ISLAND_PAGES_KEY].map((key) => store.get(key));
    putBackDemoOriginal();
    assert.deepEqual([SIDE_DOCKS_KEY, ISLAND_PAGES_KEY].map((key) => store.get(key)), changed);
    assert.equal(store.get(POSITION_KEY), original.get(POSITION_KEY));
  });
});

test("an island form the user picked after the demo stays, with its place", () => {
  afterInterruptedDemo(({ store, original, settings, setForm, play }) => {
    play("sideSplit");
    play("formPill");
    setForm("top");
    const place = JSON.stringify({ edge: "top", x: 400, y: 0 });
    store.set(POSITION_KEY, place);
    putBackDemoOriginal();
    assert.equal(settings().islandForm, "top");
    assert.equal(store.get(POSITION_KEY), place);
    assert.equal(store.get(SIDE_DOCKS_KEY), original.get(SIDE_DOCKS_KEY));
  });
});
