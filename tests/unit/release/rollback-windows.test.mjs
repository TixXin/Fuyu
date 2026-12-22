import assert from "node:assert/strict";
import test from "node:test";
import { applySnapshot } from "../../../src/desktop/ui/lib/settings-backup/localSnapshot.ts";
import { createSettingsClient } from "../../../src/desktop/ui/lib/settings-backup/settingsClient.ts";
import { fileKeys, fingerprint, settingsFileText } from "../../../src/desktop/ui/lib/settings-backup/settingsFile.ts";
import { SETTINGS_FILE_SYNCED_KEY, SETTINGS_FILE_SYNCED_KEYS_KEY } from "../../../src/desktop/ui/lib/settings-backup/storage.ts";
import { mergeFields } from "../../../src/desktop/ui/lib/settings-backup/settingsChanges.ts";
import { runtime } from "./updaterTestRuntime.mjs";

const TRANSLATION = "fuyu-translation-settings";
const LOCALE = "fuyu-locale";
const HOLD = "fuyu-rollback-started";
const RESTORE = { restoreBackupId: "pre-update-0.4.0-20261201-100000", switchToStable: false };
const OLD_SNAPSHOT = {
  [TRANSLATION]: JSON.stringify({ target: "en" }),
  [LOCALE]: "\"en\"",
};
const CURRENT = {
  [TRANSLATION]: JSON.stringify({ target: "ja", keepOpenWithContent: true }),
  [LOCALE]: "\"zh-CN\"",
};

const settled = async () => { for (let turn = 0; turn < 8; turn += 1) await new Promise(setImmediate); };

function twoWindows({ install, restoreBackup = async () => ({ ...OLD_SNAPSHOT }), cancelRestore, current = CURRENT }) {
  let fileText = settingsFileText(current, new Date(0));
  const saves = [];
  let beforeRead = null;
  const timers = new Map();
  let nextTimer = 1;
  let watching = true;
  const events = [];
  const elapse = async () => {
    for (const [id, callback] of [...timers]) {
      timers.delete(id);
      callback();
    }
    await settled();
  };
  const native = runtime({
    initialStorage: { ...current, [SETTINGS_FILE_SYNCED_KEY]: fingerprint(current) },
    restoreBackup,
    cancelRestore,
    rollbackInstall: async () => {
      await deliver();
      await install({ elapse });
      throw { code: "updater.installFailed", message: "cancelled" };
    },
  });
  const storage = native.storage;
  const setItem = storage.setItem.bind(storage);
  const removeItem = storage.removeItem.bind(storage);
  storage.setItem = (key, value) => {
    setItem(key, value);
    if (watching) events.push({ key, newValue: String(value) });
  };
  storage.removeItem = (key) => {
    const had = storage.getItem(key) !== null;
    removeItem(key);
    if (watching && had) events.push({ key, newValue: null });
  };
  const quietly = (change) => {
    watching = false;
    try { change(); } finally { watching = true; }
  };
  const island = createSettingsClient({
    read: (key) => storage.getItem(key),
    write: (keys, removed) => quietly(() => {
      for (const [key, value] of Object.entries(keys)) storage.setItem(key, value);
      for (const key of removed) storage.removeItem(key);
    }),
    readFile: async () => { await beforeRead?.(); return fileText; },
    save: async (changes) => {
      if (changes.length > 0) saves.push(changes);
      const next = { ...fileKeys(fileText) };
      for (const { key, before, after } of changes) {
        if (after === null) delete next[key];
        else next[key] = mergeFields(next[key] ?? null, before, after) ?? after;
      }
      fileText = settingsFileText(next, new Date(0));
      return next;
    },
    keepOriginal: async () => {},
    readSynced: () => storage.getItem(SETTINGS_FILE_SYNCED_KEY),
    readSyncedKeys: () => storage.getItem(SETTINGS_FILE_SYNCED_KEYS_KEY),
    saveSynced: (print, keys) => quietly(() => {
      storage.setItem(SETTINGS_FILE_SYNCED_KEYS_KEY, keys);
      storage.setItem(SETTINGS_FILE_SYNCED_KEY, print);
    }),
    setTimer: (callback) => { timers.set(nextTimer, callback); return nextTimer++; },
    clearTimer: (id) => timers.delete(id),
  });
  const islandWrites = (key, value) => {
    const replaced = storage.getItem(key);
    quietly(() => storage.setItem(key, value));
    island.onOwnWrite(key, replaced, value);
  };
  async function deliver() {
    while (events.length > 0) {
      const event = events.shift();
      island.onStorage(event);
      if (event.newValue === null) continue;
      if (event.key === TRANSLATION) {
        islandWrites(TRANSLATION, JSON.stringify({ keepOpenWithContent: false, ...JSON.parse(event.newValue) }));
      }
      if (event.key === LOCALE) islandWrites(LOCALE, event.newValue);
    }
    await settled();
  }
  return {
    native, island, islandWrites, deliver, elapse, saves,
    file: () => fileKeys(fileText),
    onNextRead: (run) => { beforeRead = async () => { beforeRead = null; await run(); }; },
    setFile: (keys) => { fileText = settingsFileText(keys, new Date(0)); },
  };
}

for (const [when, install] of [
  ["after the other window's save delay", async ({ elapse }) => { await elapse(); await elapse(); }],
  ["before the other window's save delay is over", async () => {}],
]) {
  test(`a second window saves nothing from the old backup when the installer fails ${when}`, async () => {
    const windows = twoWindows({ install });
    await windows.island.start();
    const app = await windows.native.controller({ version: "0.4.1" });
    assert.equal(await app.rollbackToVersion("0.4.0", RESTORE), false);
    await windows.deliver();
    await windows.elapse();
    await windows.elapse();

    assert.deepEqual(windows.file(), CURRENT);
    assert.deepEqual(JSON.parse(windows.native.storage.getItem(TRANSLATION)), JSON.parse(CURRENT[TRANSLATION]));
    assert.equal(windows.native.storage.getItem(LOCALE), CURRENT[LOCALE]);
    assert.equal(windows.native.storage.getItem(HOLD), null);

    windows.islandWrites(LOCALE, "\"en\"");
    await windows.elapse();
    assert.equal(windows.file()[LOCALE], "\"en\"", "changes are saved again afterwards");
  });
}

test("settings are held while the installer runs and the old backup stays in place in localStorage", async () => {
  let during = null;
  const windows = twoWindows({
    install: async ({ elapse }) => {
      await elapse();
      during = { hold: windows.native.storage.getItem(HOLD), locale: windows.native.storage.getItem(LOCALE), file: windows.file() };
    },
  });
  await windows.island.start();
  const app = await windows.native.controller({ version: "0.4.1" });
  await app.rollbackToVersion("0.4.0", RESTORE);
  assert.deepEqual(during, { hold: "0.4.0", locale: OLD_SNAPSHOT[LOCALE], file: CURRENT });
});

test("a change made just before going back is still saved after the installer fails", async () => {
  const windows = twoWindows({ install: async ({ elapse }) => elapse() });
  await windows.island.start();
  const app = await windows.native.controller({ version: "0.4.1" });
  windows.islandWrites(LOCALE, "\"ja\"");
  await app.rollbackToVersion("0.4.0", RESTORE);
  await windows.deliver();
  await windows.elapse();
  await windows.elapse();
  assert.equal(windows.file()[LOCALE], "\"ja\"");
  assert.equal(windows.native.storage.getItem(LOCALE), "\"ja\"");
});

test("settings synced in while going back are kept when the installer fails", async () => {
  const synced = { ...CURRENT, [LOCALE]: "\"ja\"" };
  const windows = twoWindows({
    install: async () => {
      windows.setFile(synced);
      await windows.island.onApplied({ keys: { [LOCALE]: "\"ja\"" }, previous: { [LOCALE]: CURRENT[LOCALE] } });
    },
  });
  await windows.island.start();
  const app = await windows.native.controller({ version: "0.4.1" });
  await app.rollbackToVersion("0.4.0", RESTORE);
  await windows.deliver();
  await windows.elapse();
  await windows.elapse();
  assert.deepEqual(windows.file(), synced);
  assert.equal(windows.native.storage.getItem(LOCALE), "\"ja\"");
});

test("a setting put back to its default on another device while going back stays that way when the installer fails", async () => {
  const windows = twoWindows({
    current: { ...CURRENT, "fuyu-todo-prefs": "{\"only\":\"here\"}" },
    install: async () => windows.setFile(CURRENT),
  });
  await windows.island.start();
  const app = await windows.native.controller({ version: "0.4.1" });
  await app.rollbackToVersion("0.4.0", RESTORE);
  await windows.deliver();
  await windows.elapse();
  await windows.elapse();
  assert.equal(windows.native.storage.getItem("fuyu-todo-prefs"), null);
  assert.deepEqual(windows.file(), CURRENT);
});

test("a window that is still starting when going back begins leaves the old backup and the file alone", async () => {
  const windows = twoWindows({ install: async () => {} });
  const { storage } = windows.native;
  windows.onNextRead(async () => {
    storage.setItem(HOLD, "0.4.0");
    applySnapshot(storage, { ...OLD_SNAPSHOT, "fuyu-todo-prefs": "{\"only\":\"old\"}" });
  });
  await windows.island.start();
  assert.equal(storage.getItem(LOCALE), OLD_SNAPSHOT[LOCALE]);
  assert.deepEqual(windows.file(), CURRENT);
});

test("settings are saved again even when the pending restore cannot be cleared", async () => {
  const windows = twoWindows({
    install: async () => {},
    cancelRestore: async () => { throw { code: "updateBackup.cancelFailed", message: "held" }; },
  });
  await windows.island.start();
  const app = await windows.native.controller({ version: "0.4.1" });
  await app.rollbackToVersion("0.4.0", RESTORE);
  await windows.deliver();
  await windows.elapse();
  assert.equal(app.getUpdateState().commandError.code, "updateBackup.cancelFailed");
  assert.equal(windows.native.storage.getItem(HOLD), null);
  windows.islandWrites(LOCALE, "\"en\"");
  await windows.elapse();
  assert.equal(windows.file()[LOCALE], "\"en\"");
});

test("the hold is never part of a backup and survives putting a backup in place", () => {
  const native = runtime({ initialStorage: { [HOLD]: "0.4.0", [LOCALE]: "\"en\"" } });
  applySnapshot(native.storage, { [LOCALE]: "\"ja\"", [HOLD]: "0.3.0" });
  assert.equal(native.storage.getItem(HOLD), "0.4.0");
});
