import assert from "node:assert/strict";
import test from "node:test";
import { isBackupKey } from "../../../src/desktop/ui/lib/settings-backup/backup.ts";
import { mergeFields, sameSetting, unsavedChanges } from "../../../src/desktop/ui/lib/settings-backup/settingsChanges.ts";
import { createSettingsClient, SAVE_DELAY_MS } from "../../../src/desktop/ui/lib/settings-backup/settingsClient.ts";
import { fileKeys, fingerprint, settingsFileText } from "../../../src/desktop/ui/lib/settings-backup/settingsFile.ts";
import { watchOwnWrites } from "../../../src/desktop/ui/lib/settings-backup/storage.ts";

const SETTINGS = "fuyu-settings";
const text = (value) => JSON.stringify(value);

function kernel(keys) {
  const state = { file: keys === null ? null : settingsFileText(keys, new Date(0)), saves: [], broken: false };
  return {
    state,
    keys: () => fileKeys(state.file),
    setting: (key = SETTINGS) => JSON.parse(fileKeys(state.file)[key]),
    readFile: async () => state.file,
    save: async (changes, complete) => {
      if (state.broken) throw new Error("the disk is full");
      const stored = fileKeys(state.file);
      if ((stored === null) !== complete) return null;
      state.saves.push(changes);
      const next = { ...stored };
      for (const { key, before, after } of changes) {
        if (after === null) delete next[key];
        else next[key] = next[key] === undefined || next[key] === before ? after : (mergeFields(next[key], before, after) ?? after);
      }
      state.file = settingsFileText(next, new Date(0));
      return next;
    },
  };
}

const settled = async () => {
  for (let turn = 0; turn < 5; turn += 1) await new Promise((resolve) => setImmediate(resolve));
};

function computer(store, home) {
  const windows = [];
  let synced = null;
  let syncedKeys = null;
  const open = (options = {}) => {
    const window = { inbox: [], timers: new Map() };
    let nextTimer = 1;
    const write = (key, after) => {
      const replaced = store.get(key) ?? null;
      if (after === null) store.delete(key);
      else store.set(key, after);
      if (!isBackupKey(key)) return;
      window.client.onOwnWrite(key, replaced, after);
      if (replaced === after) return;
      for (const other of windows) if (other !== window) other.inbox.push({ key, newValue: after });
    };
    window.write = (key, value) => write(key, typeof value === "string" || value === null ? value : text(value));
    window.receive = () => window.inbox.splice(0).forEach((event) => window.client.onStorage(event));
    window.client = createSettingsClient({
      read: (key) => store.get(key) ?? null,
      write(keys, removed) {
        for (const [key, value] of Object.entries(keys)) write(key, value);
        for (const key of removed) write(key, null);
      },
      readFile: home.readFile,
      save: home.save,
      keepOriginal: options.keepOriginal ?? (async () => undefined),
      readSynced: () => synced,
      readSyncedKeys: () => syncedKeys,
      saveSynced: (print, keys) => {
        synced = print;
        syncedKeys = keys;
      },
      setTimer: (callback, ms) => {
        window.timers.set(nextTimer, { callback, ms });
        return nextTimer++;
      },
      clearTimer: (id) => window.timers.delete(id),
    });
    window.elapse = async () => {
      for (const [id, { callback }] of [...window.timers]) {
        window.timers.delete(id);
        callback();
      }
      await settled();
    };
    windows.push(window);
    return window;
  };
  return {
    open,
    synced: () => synced,
    setSynced: (print) => {
      synced = print;
    },
    forgetSyncedKeys: () => {
      syncedKeys = null;
    },
  };
}

async function running(keys, count = 1) {
  const store = new Map(Object.entries(keys));
  const home = kernel(keys);
  const machine = computer(store, home);
  machine.setSynced(fingerprint(keys));
  const windows = Array.from({ length: count }, () => machine.open());
  for (const window of windows) await window.client.start();
  return { store, home, machine, windows };
}

const read = (store, key = SETTINGS) => JSON.parse(store.get(key));

async function quietly(run) {
  const original = console.error;
  const errors = [];
  console.error = (...parts) => errors.push(parts);
  try {
    await run(errors);
  } finally {
    console.error = original;
  }
}

test("a change made in any window reaches the file, and dragging a slider saves once", async () => {
  const { home, machine, windows: [window] } = await running({ [SETTINGS]: text({ opacity: 60 }) });
  for (let opacity = 61; opacity <= 85; opacity += 1) window.write(SETTINGS, { opacity });
  window.write("fuyu-panel-preview", "{}");
  assert.deepEqual([...window.timers.values()].map(({ ms }) => ms), [SAVE_DELAY_MS]);
  assert.equal(home.state.saves.length, 0);
  await window.elapse();
  assert.deepEqual(home.state.saves, [[{ key: SETTINGS, before: text({ opacity: 60 }), after: text({ opacity: 85 }) }]]);
  assert.equal(machine.synced(), fingerprint(home.keys()));

  window.write(SETTINGS, { opacity: 92 });
  window.client.flush();
  await settled();
  assert.deepEqual(home.setting(), { opacity: 92 });
  assert.equal(window.timers.size, 0);
});

test("two windows changing different settings at the same moment keep both, whoever is saved first", async () => {
  for (const order of [[0, 1], [1, 0]]) {
    const { store, home, machine, windows } = await running({ [SETTINGS]: text({ opacity: 90, panelWidth: 480 }) }, 2);
    windows[0].write(SETTINGS, { opacity: 60, panelWidth: 480 });
    windows[1].write(SETTINGS, { opacity: 90, panelWidth: 900 });
    for (const index of order) await windows[index].elapse();
    assert.deepEqual(home.setting(), { opacity: 60, panelWidth: 900 });
    assert.deepEqual(read(store), { opacity: 60, panelWidth: 900 });
    assert.equal(machine.synced(), fingerprint(home.keys()));
  }
});

test("a window that saw the other one's change builds on it", async () => {
  const { home, windows } = await running({ [SETTINGS]: text({ opacity: 90 }) }, 2);
  windows[0].write(SETTINGS, { opacity: 60 });
  await windows[0].elapse();
  windows[1].receive();
  windows[1].write(SETTINGS, { opacity: 90 });
  await windows[1].elapse();
  assert.deepEqual(home.setting(), { opacity: 90 });
});

test("a setting reset to nothing is removed and can be set again", async () => {
  const { home, windows: [window] } = await running({ "fuyu-locale": "en", "fuyu-collapsed-items": "[]" });
  window.write("fuyu-collapsed-items", null);
  await window.elapse();
  assert.deepEqual(home.keys(), { "fuyu-locale": "en" });
  window.write("fuyu-collapsed-items", "[2]");
  window.write("fuyu-collapsed-items", "[3]");
  await window.elapse();
  assert.deepEqual(home.state.saves.at(-1), [{ key: "fuyu-collapsed-items", before: null, after: "[3]" }]);
});

test("a window opened after a sync shows the new value and does not send its old one back", async () => {
  const { store, home, machine } = await running({ [SETTINGS]: text({ opacity: 90 }), "fuyu-locale": "en" });
  await home.save([{ key: SETTINGS, before: text({ opacity: 90 }), after: text({ opacity: 50 }) }], false);
  const saves = home.state.saves.length;
  await machine.open().client.start();
  assert.deepEqual(read(store), { opacity: 50 });
  assert.equal(home.state.saves.length, saves);
  assert.equal(machine.synced(), fingerprint(home.keys()));
});

test("what a window did not get to save before closing is saved by the next one", async () => {
  const { store, home, machine } = await running({ [SETTINGS]: text({ opacity: 90 }) });
  store.set(SETTINGS, text({ opacity: 33 }));
  await machine.open().client.start();
  assert.deepEqual(home.setting(), { opacity: 33 });
});

test("a change made while the file is still being read is kept on top of a newer file", async () => {
  const start = { opacity: 90, panelWidth: 480 };
  const { store, home, machine } = await running({ [SETTINGS]: text(start) });
  await home.save([{ key: SETTINGS, before: text(start), after: text({ opacity: 50, panelWidth: 480 }) }], false);
  const window = machine.open();
  const started = window.client.start();
  window.write(SETTINGS, { opacity: 90, panelWidth: 700 });
  await started;
  assert.deepEqual(home.setting(), { opacity: 50, panelWidth: 700 });
  assert.deepEqual(read(store), { opacity: 50, panelWidth: 700 });
});

test("a sync only touches what changed on the other computer", async () => {
  const start = { panelWidth: 480, opacity: 90, removedField: "old" };
  const { store, home, machine, windows: [window] } = await running({ [SETTINGS]: text(start) });
  window.write(SETTINGS, { ...start, panelWidth: 1080 });
  const synced = { panelWidth: 480, opacity: 80 };
  await home.save([{ key: SETTINGS, before: text(start), after: text(synced) }], false);
  await window.client.onApplied({ keys: { [SETTINGS]: text(synced), "not-a-setting": "x" }, previous: { [SETTINGS]: text(start) } });
  assert.deepEqual(read(store), { panelWidth: 1080, opacity: 80 });
  assert.equal(store.has("not-a-setting"), false);
  await window.elapse();
  assert.deepEqual(home.setting(), { panelWidth: 1080, opacity: 80 });
  assert.equal(machine.synced(), fingerprint(home.keys()));
});

test("a setting put back to its default on the other computer goes back here too", async () => {
  const LAYOUT = "fuyu-collapsed-items";
  const PAGES = "fuyu-island-pages";
  const { store, home, windows: [window] } = await running({ [SETTINGS]: text({ opacity: 90 }), [LAYOUT]: text({ order: ["music"] }), [PAGES]: text({ order: ["todo"] }) });
  window.write(PAGES, { order: ["calendar"] });
  await home.save([{ key: LAYOUT, before: text({ order: ["music"] }), after: null }], false);
  await window.client.onApplied({ keys: {}, previous: {}, removed: [LAYOUT, PAGES, "not-a-setting"] });
  assert.equal(store.has(LAYOUT), false);
  assert.equal(store.get(PAGES), text({ order: ["calendar"] }));
  await window.elapse();
  assert.equal(LAYOUT in home.keys(), false);
});

test("a setting put back to its default while no window was open stays that way when one opens", async () => {
  const LAYOUT = "fuyu-collapsed-items";
  const { store, home, machine } = await running({ [SETTINGS]: text({ opacity: 90 }), [LAYOUT]: text({ order: ["music"] }) });
  await home.save([{ key: LAYOUT, before: text({ order: ["music"] }), after: null }], false);
  const saves = home.state.saves.length;
  await machine.open().client.start();
  assert.equal(store.has(LAYOUT), false);
  assert.equal(LAYOUT in home.keys(), false);
  assert.equal(home.state.saves.length, saves);
  assert.equal(machine.synced(), fingerprint(home.keys()));
});

test("a setting added here but not saved yet is kept when the file changed meanwhile", async () => {
  const LAYOUT = "fuyu-collapsed-items";
  const added = text({ order: ["music"] });
  const change = [{ key: SETTINGS, before: text({ opacity: 90 }), after: text({ opacity: 50 }) }];
  const { store, home, machine } = await running({ [SETTINGS]: text({ opacity: 90 }) });
  store.set(LAYOUT, added);
  await home.save(change, false);
  await machine.open().client.start();
  assert.equal(store.get(LAYOUT), added);
  assert.equal(home.keys()[LAYOUT], added);
  assert.deepEqual(read(store), { opacity: 50 });

  const upgraded = await running({ [SETTINGS]: text({ opacity: 90 }) });
  upgraded.machine.forgetSyncedKeys();
  upgraded.store.set(LAYOUT, added);
  await upgraded.home.save(change, false);
  await upgraded.machine.open().client.start();
  assert.equal(upgraded.home.keys()[LAYOUT], added, "without a record of what was in the file nothing is deleted");
});

test("without a copy of the original nothing is overwritten on either side, and it is tried again", async () => {
  const store = new Map([[SETTINGS, text({ opacity: 33 })]]);
  const home = kernel({ [SETTINGS]: text({ opacity: 90 }) });
  let full = true;
  const window = computer(store, home).open({
    keepOriginal: async () => {
      if (full) throw new Error("the disk is full");
    },
  });
  await quietly(async (errors) => {
    await window.client.start();
    window.write("fuyu-locale", "en");
    await window.elapse();
    assert.deepEqual(read(store), { opacity: 33 });
    assert.deepEqual(home.setting(), { opacity: 90 });
    assert.equal(home.state.saves.length, 0);
    assert.equal(errors.length, 2);
  });
  full = false;
  await window.elapse();
  assert.equal(home.keys()["fuyu-locale"], "en");
  assert.deepEqual(read(store), { opacity: 90 });
});

test("a save that failed is sent again with what changed since", async () => {
  const start = { opacity: 90, panelWidth: 480 };
  const { home, windows: [window] } = await running({ [SETTINGS]: text(start) });
  home.state.broken = true;
  await quietly(async () => {
    window.write(SETTINGS, { opacity: 60, panelWidth: 480 });
    await window.elapse();
  });
  window.write(SETTINGS, { opacity: 60, panelWidth: 700 });
  home.state.broken = false;
  await window.elapse();
  assert.deepEqual(home.state.saves, [[{ key: SETTINGS, before: text(start), after: text({ opacity: 60, panelWidth: 700 }) }]]);
});

test("a missing or unreadable file is made again from everything the page has", async () => {
  const keys = { [SETTINGS]: text({ opacity: 33 }), "fuyu-locale": "en" };
  for (const file of [null, "{ broken"]) {
    const store = new Map(Object.entries(keys));
    const home = kernel(null);
    home.state.file = file;
    await computer(store, home).open().client.start();
    assert.deepEqual(home.keys(), keys);
    assert.deepEqual(Object.fromEntries(store), keys);
  }
  const { home, windows: [window] } = await running(keys);
  home.state.file = null;
  window.write("fuyu-locale", "zh-CN");
  await window.elapse();
  assert.deepEqual(home.keys(), { ...keys, "fuyu-locale": "zh-CN" });
});

test("the built-in switches in the file are the kernel's, so a page with old ones sends nothing", () => {
  const local = { [SETTINGS]: text({ opacity: 90, todoEnabled: true }), "fuyu-voice-input": text({ enabled: false, shortcut: "F9" }) };
  const file = {
    [SETTINGS]: text({ mailEnabled: false, todoEnabled: false, opacity: 90 }),
    "fuyu-voice-input": text({ shortcut: "F9", enabled: true }),
    "fuyu-qq-notifications-enabled": "false",
  };
  assert.deepEqual(unsavedChanges(local, file), []);
  assert.equal(sameSetting(SETTINGS, text({ opacity: 90 }), text({ opacity: 91 })), false);
  assert.equal(sameSetting("fuyu-locale", "en", "zh-CN"), false);
});

test("a setting the page had before the file did is sent as found there, a new one as written", async () => {
  const DAILY = "fuyu-daily-widgets";
  const home = kernel({ [SETTINGS]: text({ opacity: 60 }) });
  const store = new Map([[SETTINGS, text({ opacity: 60 })], [DAILY, text({ version: 1, note: "old" })]]);
  const machine = computer(store, home);
  machine.setSynced(fingerprint(home.keys()));
  const window = machine.open();
  await window.client.start();
  assert.deepEqual(home.state.saves.flat().map(({ key, found }) => [key, found]), [[DAILY, true]]);
  window.write("fuyu-locale", "en");
  await window.elapse();
  assert.equal(home.state.saves.at(-1)[0].found, undefined);
});

test("a sync for daily widgets updates synced fields and resets while keeping local pomodoro running", async () => {
  const DAILY = "fuyu-daily-widgets";
  const base = { version: 1, water: { "2026-12-25": 4 }, habits: {}, checkins: ["2026-12-25"], focus: {}, note: "", pomodoro: { endsAt: null, leftMs: 1_500_000, minutes: 25 }, waterGoal: 10 };
  const { store, home, machine, windows: [window] } = await running({ [DAILY]: text(base) });
  window.write(DAILY, { ...base, pomodoro: { endsAt: 1_800_001_000_000, leftMs: 1_200_000, minutes: 25 } });
  const synced = { version: 1, water: { "2026-12-25": 4, "2026-12-26": 2 }, habits: {}, checkins: ["2026-12-25", "2026-12-26"], focus: {}, note: "synced note", pomodoro: base.pomodoro, countdowns: [{ name: "Deadline", date: "2027-03-01" }], countdownAt: 0 };
  await home.save([{ key: DAILY, before: text(base), after: text(synced) }], false);
  await window.client.onApplied({ keys: { [DAILY]: text(synced) }, previous: { [DAILY]: text(base) } });
  const applied = read(store, DAILY);
  assert.deepEqual(applied.water, { "2026-12-25": 4, "2026-12-26": 2 });
  assert.deepEqual(applied.checkins, ["2026-12-25", "2026-12-26"]);
  assert.equal(applied.note, "synced note");
  assert.deepEqual(applied.countdowns, [{ name: "Deadline", date: "2027-03-01" }]);
  assert.equal("waterGoal" in applied, false);
  assert.deepEqual(applied.pomodoro, { endsAt: 1_800_001_000_000, leftMs: 1_200_000, minutes: 25 });
  await window.elapse();
  assert.equal(machine.synced(), fingerprint(home.keys()));
});

test("every way of writing a setting to localStorage is noticed, and other keys and stores are left alone", () => {
  class FakeStorage {
    #values = new Map();
    getItem(key) {
      return this.#values.get(String(key)) ?? null;
    }
    setItem(key, value) {
      this.#values.set(String(key), String(value));
    }
    removeItem(key) {
      this.#values.delete(String(key));
    }
  }
  const previous = globalThis.window;
  const [localStorage, sessionStorage] = [new FakeStorage(), new FakeStorage()];
  globalThis.window = { localStorage };
  try {
    const writes = [];
    watchOwnWrites((...write) => writes.push(write));
    localStorage.setItem("fuyu-wechat-expose-ui", true);
    localStorage.setItem("fuyu-wechat-expose-ui", "false");
    localStorage.removeItem("fuyu-wechat-expose-ui");
    localStorage.setItem("fuyu-position", "{}");
    sessionStorage.setItem("fuyu-locale", "en");
    assert.deepEqual(writes, [
      ["fuyu-wechat-expose-ui", null, "true"],
      ["fuyu-wechat-expose-ui", "true", "false"],
      ["fuyu-wechat-expose-ui", "false", null],
    ]);
    assert.equal(localStorage.getItem("fuyu-wechat-expose-ui"), null);
    assert.equal(localStorage.getItem("fuyu-position"), "{}");
    assert.equal(sessionStorage.getItem("fuyu-locale"), "en");
  } finally {
    if (previous === undefined) delete globalThis.window;
    else globalThis.window = previous;
  }
});
