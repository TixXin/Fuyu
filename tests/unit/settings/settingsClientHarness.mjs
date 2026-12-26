import { isBackupKey } from "../../../src/desktop/ui/lib/settings-backup/backup.ts";
import { mergeFields } from "../../../src/desktop/ui/lib/settings-backup/settingsChanges.ts";
import { createSettingsClient } from "../../../src/desktop/ui/lib/settings-backup/settingsClient.ts";
import { fileKeys, fingerprint, settingsFileText } from "../../../src/desktop/ui/lib/settings-backup/settingsFile.ts";

export const SETTINGS = "fuyu-settings";
export const text = (value) => JSON.stringify(value);

export function kernel(keys) {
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

export const settled = async () => {
  for (let turn = 0; turn < 5; turn += 1) await new Promise((resolve) => setImmediate(resolve));
};

export function computer(store, home) {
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

export async function running(keys, count = 1) {
  const store = new Map(Object.entries(keys));
  const home = kernel(keys);
  const machine = computer(store, home);
  machine.setSynced(fingerprint(keys));
  const windows = Array.from({ length: count }, () => machine.open());
  for (const window of windows) await window.client.start();
  return { store, home, machine, windows };
}

export const read = (store, key = SETTINGS) => JSON.parse(store.get(key));
