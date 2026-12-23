import assert from "node:assert/strict";
import test from "node:test";
import { AGENT_PUSH_STORAGE_KEY, normalizeAgentPushSettings } from "../../../src/desktop/ui/features/agent-status/push/storage.ts";
import { createDesktopWidgetsStorageSync } from "../../../src/desktop/ui/features/desktop-widgets/storageSync.ts";
import { normalizeScreenshotSettings } from "../../../src/desktop/ui/features/screenshot/settings.ts";
import { SCREENSHOT_SETTINGS_KEY } from "../../../src/desktop/ui/features/screenshot/storage.ts";
import { normalizeTranslationSettings, STORAGE_KEY as TRANSLATION_KEY } from "../../../src/desktop/ui/lib/ai-services/storage.ts";
import { isBackupKey } from "../../../src/desktop/ui/lib/settings-backup/backup.ts";
import { mergeChange, settingChange } from "../../../src/desktop/ui/lib/settings-backup/settingsChanges.ts";
import { createSettingsClient } from "../../../src/desktop/ui/lib/settings-backup/settingsClient.ts";
import { fileKeys, settingsFileText } from "../../../src/desktop/ui/lib/settings-backup/settingsFile.ts";
import { DEFAULT_SETTINGS, normalizeSettings } from "../../../src/desktop/ui/lib/settings/settings.ts";
import { SETTINGS_PRESETS_STORAGE_KEY, STORAGE_KEY } from "../../../src/desktop/ui/lib/settings/storage.ts";
import { createSettingsSyncController } from "../../../src/desktop/ui/lib/settings/useIslandSettings.ts";
import { storedSinceRender } from "../../../src/desktop/ui/lib/storedState.ts";

const TOOL = { process: "tool.exe", name: "Tool" };
const OTHER = { process: "other.exe", name: "Other" };
const parse = (text) => (text === undefined || text === null ? undefined : JSON.parse(text));
const same = (left, right) => JSON.stringify(left) === JSON.stringify(right);

function mergeLists(now, old, next) {
  const id = (item) => item?.id ?? item?.process;
  if (![now, old, next].every((list) => Array.isArray(list) && list.every((item) => typeof id(item) === "string"))) return next;
  const find = (list, wanted) => list.find((item) => id(item) === wanted);
  return [...new Set([...now, ...next].map(id))].flatMap((wanted) => {
    const [before, after] = [find(old, wanted), find(next, wanted)];
    const kept = same(before, after) ? find(now, wanted) : after;
    return kept ? [kept] : [];
  });
}

function kernelMerge(current, { before, after, tidied = [] }) {
  if (after === null || current === undefined || current === before) return after;
  const [now, old, next] = [parse(current), parse(before), parse(after)];
  if (Array.isArray(next)) return JSON.stringify(mergeLists(now, old ?? [], next));
  const merged = { ...now };
  for (const field of new Set([...Object.keys(old ?? {}), ...Object.keys(next)])) {
    if (same(old?.[field], next[field]) || (tidied.includes(field) && !same(now[field], old?.[field]))) continue;
    if (field in next) merged[field] = field in now ? mergeLists(now[field], old?.[field] ?? [], next[field]) : next[field];
    else delete merged[field];
  }
  return JSON.stringify(merged);
}

function computer(local, file) {
  const store = new Map(Object.entries(local).map(([key, value]) => [key, JSON.stringify(value)]));
  const state = { text: settingsFileText(Object.fromEntries(Object.entries(file).map(([key, value]) => [key, JSON.stringify(value)])), new Date(0)), confirmed: [], broken: 0 };
  const windows = [];
  let synced = "written by the older version";
  let syncedKeys = null;
  const saved = (key) => parse(fileKeys(state.text)[key]);
  const open = () => {
    const window = { timers: [], inbox: [], listeners: [] };
    const write = (key, after) => {
      const replaced = store.get(key) ?? null;
      if (after === null) store.delete(key);
      else store.set(key, after);
      if (isBackupKey(key)) window.client.onOwnWrite(key, replaced, after);
      if (replaced !== after) for (const other of windows) if (other !== window) other.inbox.push({ key, newValue: after });
    };
    window.write = (key, value) => write(key, JSON.stringify(value));
    window.receive = () => {
      for (const event of window.inbox.splice(0)) {
        window.client.onStorage(event);
        for (const listener of window.listeners) listener(event);
      }
    };
    window.client = createSettingsClient({
      read: (key) => store.get(key) ?? null,
      write(keys, removed) {
        for (const [key, value] of [...Object.entries(keys), ...removed.map((key) => [key, null])]) {
          write(key, value);
          for (const listener of window.listeners) listener({ key, newValue: value });
        }
      },
      readFile: async () => state.text,
      save: async (changes) => {
        if (state.broken > 0) {
          state.broken -= 1;
          throw new Error("the disk is full");
        }
        const keys = fileKeys(state.text);
        for (const change of changes) keys[change.key] = kernelMerge(keys[change.key], change);
        state.text = settingsFileText(keys, new Date(0));
        return keys;
      },
      keepOriginal: async () => undefined,
      readSynced: () => synced,
      readSyncedKeys: () => syncedKeys,
      saveSynced: (print, keys) => {
        synced = print;
        syncedKeys = keys;
      },
      caughtUp: async () => {
        state.confirmed.push(fileKeys(state.text));
      },
      setTimer: (callback) => window.timers.push(callback),
      clearTimer: () => window.timers.splice(0),
    });
    window.elapse = async () => {
      for (const callback of window.timers.splice(0)) callback();
      for (let turn = 0; turn < 8; turn += 1) await new Promise((resolve) => setImmediate(resolve));
    };
    window.page = (key, normalize) => {
      let shown = normalize(parse(store.get(key)));
      window.listeners.push((event) => {
        if (event.key === key) shown = normalize(parse(store.get(key)));
      });
      return {
        shown: () => shown,
        save(edit = {}) {
          shown = { ...shown, ...edit };
          window.write(key, shown);
        },
      };
    };
    windows.push(window);
    return window;
  };
  return { store, state, open, saved, stored: (key) => parse(store.get(key)) };
}

const island = (value) => (value === undefined ? DEFAULT_SETTINGS : normalizeSettings(value));
const FILLED = [
  { key: STORAGE_KEY, field: "notFullscreenApps", value: [TOOL], normalize: island, edit: { musicWheelReverse: true } },
  { key: AGENT_PUSH_STORAGE_KEY, field: "titleOnly", value: true, normalize: normalizeAgentPushSettings, edit: { awayMinutes: 10 } },
  { key: SCREENSHOT_SETTINGS_KEY, field: "historyDays", value: 0, normalize: normalizeScreenshotSettings, edit: { delaySeconds: 10 } },
  { key: TRANSLATION_KEY, field: "provider", value: "ecdict", normalize: normalizeTranslationSettings, edit: { autoTranslate: true } },
];
const EDITABLE = { [STORAGE_KEY]: { musicWheelReverse: false }, [AGENT_PUSH_STORAGE_KEY]: { awayMinutes: 2 }, [SCREENSHOT_SETTINGS_KEY]: { delaySeconds: 3 }, [TRANSLATION_KEY]: { autoTranslate: false } };

function upgraded({ key, field, value, normalize }) {
  const older = { ...normalize({}), ...EDITABLE[key] };
  delete older[field];
  return computer({ [key]: older }, { [key]: { ...older, [field]: value } });
}

for (const setting of FILLED) {
  const { key, field, value, normalize, edit } = setting;

  test(`${field}: a page that shows first and only fills in the default keeps what was put back`, async () => {
    const { state, open, saved, stored } = upgraded(setting);
    const window = open();
    const page = window.page(key, normalize);
    page.save();
    assert.notDeepEqual(stored(key)[field], value, "the page starts without the value");
    await window.client.start();
    await window.elapse();
    assert.deepEqual(saved(key)[field], value);
    assert.deepEqual(stored(key)[field], value);
    assert.deepEqual(page.shown()[field], value);
    assert.deepEqual(state.confirmed.map((keys) => parse(keys[key])[field]), [value], "checked once, with the value in place");
  });

  test(`${field}: the default saved before the file was read is not written either`, async () => {
    const { open, saved, stored } = upgraded(setting);
    const window = open();
    window.page(key, normalize).save();
    await window.elapse();
    assert.deepEqual(saved(key)[field], value);
    await window.client.start();
    assert.deepEqual([saved(key)[field], stored(key)[field]], [value, value]);
  });

  test(`${field}: another setting changed during the start is saved next to what was put back`, async () => {
    const { open, saved, stored } = upgraded(setting);
    const window = open();
    const page = window.page(key, normalize);
    page.save();
    const started = window.client.start();
    page.save(edit);
    await started;
    await window.elapse();
    for (const now of [saved(key), stored(key), page.shown()]) assert.deepEqual({ ...edit, [field]: now[field] }, { ...edit, [field]: value });
    for (const now of [saved(key), stored(key)]) assert.deepEqual(now[Object.keys(edit)[0]], Object.values(edit)[0]);
  });

  test(`${field}: windows that open at the same moment all end up with it, whoever is first`, async () => {
    for (const order of [[0, 1], [1, 0]]) {
      const { state, open, saved, stored } = upgraded(setting);
      const windows = [open(), open()];
      const pages = windows.map((window) => window.page(key, normalize));
      await windows[order[0]].client.start();
      for (const index of order) pages[index].save(index === 1 ? edit : {});
      await windows[order[1]].client.start();
      for (const index of [...order, ...order]) {
        windows[index].receive();
        await windows[index].elapse();
      }
      assert.deepEqual([saved(key)[field], stored(key)[field]], [value, value]);
      assert.deepEqual(saved(key)[Object.keys(edit)[0]], Object.values(edit)[0]);
      assert.equal(state.confirmed.length, 2);
    }
  });

  test(`${field}: a page with no settings of its own does not write its defaults over the file`, async () => {
    const kept = { ...normalize({}), ...edit, [field]: value };
    const { open, saved, stored } = computer({}, { [key]: kept });
    const window = open();
    window.page(key, normalize).save();
    await window.client.start();
    await window.elapse();
    assert.deepEqual(saved(key), kept);
    assert.deepEqual(stored(key), kept);
  });
}

test("a save that failed during the start still does not carry the filled in default, and the check waits for it", async () => {
  const original = console.error;
  console.error = () => {};
  try {
    const { state, open, saved } = upgraded(FILLED[0]);
    const window = open();
    const page = window.page(STORAGE_KEY, island);
    state.broken = 1;
    page.save({ musicWheelReverse: true });
    await window.client.start();
    assert.equal(state.confirmed.length, 0);
    page.save({ tuckLipWidth: page.shown().tuckLipWidth, pageArrows: false });
    await window.elapse();
    assert.deepEqual(saved(STORAGE_KEY).notFullscreenApps, [TOOL]);
    assert.deepEqual([saved(STORAGE_KEY).musicWheelReverse, saved(STORAGE_KEY).pageArrows], [true, false]);
    assert.equal(state.confirmed.length, 1);
  } finally {
    console.error = original;
  }
});

test("a sync that arrives during the start does not bring the default back", async () => {
  const { open, saved, stored } = upgraded(FILLED[1]);
  const window = open();
  const page = window.page(AGENT_PUSH_STORAGE_KEY, normalizeAgentPushSettings);
  page.save();
  const before = JSON.stringify(saved(AGENT_PUSH_STORAGE_KEY));
  const after = JSON.stringify({ ...saved(AGENT_PUSH_STORAGE_KEY), awayMinutes: 5 });
  await window.client.onApplied({ keys: { [AGENT_PUSH_STORAGE_KEY]: after }, previous: { [AGENT_PUSH_STORAGE_KEY]: before } });
  await window.client.start();
  await window.elapse();
  assert.equal(saved(AGENT_PUSH_STORAGE_KEY).titleOnly, true);
  assert.equal(stored(AGENT_PUSH_STORAGE_KEY).titleOnly, true);
});

test("what the user really picks during the start wins, and an app added then joins the list", async () => {
  const { open, saved, stored } = upgraded(FILLED[0]);
  const window = open();
  const page = window.page(STORAGE_KEY, island);
  page.save();
  page.save({ notFullscreenApps: [OTHER] });
  await window.client.start();
  await window.elapse();
  const listed = (apps) => apps.map(({ process }) => process).sort();
  assert.deepEqual(listed(saved(STORAGE_KEY).notFullscreenApps), ["other.exe", "tool.exe"]);
  assert.deepEqual(stored(STORAGE_KEY).notFullscreenApps, saved(STORAGE_KEY).notFullscreenApps);

  page.save({ notFullscreenApps: [] });
  await window.elapse();
  assert.deepEqual(saved(STORAGE_KEY).notFullscreenApps, [], "emptied after it was shown");

  const history = upgraded(FILLED[2]);
  const settings = history.open();
  const shown = settings.page(SCREENSHOT_SETTINGS_KEY, normalizeScreenshotSettings);
  shown.save({ historyDays: 30 });
  await settings.client.start();
  await settings.elapse();
  assert.equal(history.saved(SCREENSHOT_SETTINGS_KEY).historyDays, 30);
});

test("a preset deleted during the start does not take the ones put back with it", async () => {
  const presets = (ids) => ids.map((id) => ({ id, name: id }));
  const key = SETTINGS_PRESETS_STORAGE_KEY;
  const { open, saved, stored } = computer({ [key]: presets(["a", "b", "c"]) }, { [key]: presets(["a", "b", "c", "d", "e"]) });
  const window = open();
  window.write(key, presets(["a", "c"]));
  await window.client.start();
  await window.elapse();
  assert.deepEqual(saved(key).map(({ id }) => id), ["a", "c", "d", "e"]);
  assert.deepEqual(stored(key), saved(key));
});

test("the default of a setting the file does not have is still saved", async () => {
  const { open, saved } = computer({ [STORAGE_KEY]: { opacity: 60 } }, { [STORAGE_KEY]: { opacity: 60 } });
  const window = open();
  window.page(STORAGE_KEY, island).save();
  await window.client.start();
  await window.elapse();
  assert.deepEqual(saved(STORAGE_KEY).notFullscreenApps, []);
});

test("settings that arrive between showing the page and its first save are not written over", () => {
  let raw = JSON.stringify({ opacity: 60 });
  const page = createSettingsSyncController({ load: () => normalizeSettings(JSON.parse(raw)), readRaw: () => raw, writeRaw: (text) => { raw = text; } });
  raw = JSON.stringify({ opacity: 60, notFullscreenApps: [TOOL] });
  page.syncInitial();
  assert.deepEqual(JSON.parse(raw).notFullscreenApps, [TOOL]);
  assert.deepEqual(page.get().notFullscreenApps, [TOOL]);

  const atRender = { provider: "deepseek" };
  assert.deepEqual(storedSinceRender(atRender, atRender, () => ({ provider: "ecdict" })), { provider: "ecdict" });
  assert.equal(storedSinceRender(atRender, atRender, () => ({ provider: "deepseek" })), null);
  assert.equal(storedSinceRender({ provider: "openai" }, atRender, () => ({ provider: "ecdict" })), null, "picked by the user");
});

test("a desktop card changed before the page read the file keeps the style that was put back", async () => {
  const card = (appearance, x) => ({ enabled: true, widgets: [{ id: "w1", widgetId: "clock", size: "s", x, y: 0, appearance }] });
  let local = JSON.stringify(card({ material: "solid", opacity: 80 }, 0));
  let host = JSON.stringify(card({ preset: "ios-solid", material: "solid", opacity: 80 }, 0));
  let version = 1;
  const sync = createDesktopWidgetsStorageSync({
    sourceId: "test",
    hasHost: () => true,
    readLocal: () => local,
    writeLocal: (raw) => { local = raw; },
    loadHost: async () => ({ raw: host, version }),
    saveHost: async (raw, { before }) => {
      if (before !== host) return { saved: false, conflict: true, raw: host, version };
      host = raw;
      version += 1;
      return { saved: true, conflict: false, raw, version };
    },
    onChange: () => {},
    onError: (kind, error) => assert.fail(`${kind}: ${error}`),
    setTimer: () => 0,
    clearTimer: () => {},
  });
  const shown = sync.load();
  sync.save({ ...shown, enabled: false });
  await sync.flush();
  assert.equal(JSON.parse(host).enabled, false);
  assert.equal(JSON.parse(host).widgets[0]?.appearance?.preset, "ios-solid");
});

test("tuck choices the page only filled in do not replace the ones put back", () => {
  const before = JSON.stringify({ musicWheelReverse: true });
  const shown = normalizeSettings(JSON.parse(before));
  const change = settingChange(STORAGE_KEY, before, JSON.stringify(shown));
  const putBack = { appAutoTuck: false, tuckScenesKept: ["fullscreen"] };
  const merged = JSON.parse(mergeChange(JSON.stringify({ musicWheelReverse: true, ...putBack }), change));
  assert.deepEqual({ appAutoTuck: merged.appAutoTuck, tuckScenesKept: merged.tuckScenesKept }, putBack);
  const chosen = settingChange(STORAGE_KEY, JSON.stringify({ ...shown, ...putBack }), JSON.stringify(shown));
  const changedBack = JSON.parse(mergeChange(JSON.stringify({ ...shown, ...putBack }), chosen));
  assert.equal(changedBack.appAutoTuck, true, "a choice made on the page counts, also when it is the default");
});
