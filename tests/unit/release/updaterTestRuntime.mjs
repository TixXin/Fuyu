import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { runInNewContext } from "node:vm";
import ts from "typescript";
import * as storage from "../../../src/desktop/ui/features/updater/storage.ts";
import { nextUpdateCheckAt } from "../../../src/desktop/ui/features/updater/checkSchedule.ts";
import * as rollback from "../../../src/desktop/ui/features/updater/rollback.ts";
import * as localSnapshot from "../../../src/desktop/ui/lib/settings-backup/localSnapshot.ts";
import * as rollbackHold from "../../../src/desktop/ui/lib/settings-backup/rollbackHold.ts";
import * as settingsBackupStorage from "../../../src/desktop/ui/lib/settings-backup/storage.ts";
import * as wholePage from "../../../src/desktop/ui/lib/settings-backup/wholePage.ts";
import { isNativeError } from "../../../src/desktop/ui/i18n/nativeError.ts";

class FakeStorage {
  #store;
  constructor(initial) {
    this.#store = new Map(Object.entries(initial));
  }
  get length() { return this.#store.size; }
  key(index) { return [...this.#store.keys()][index] ?? null; }
  getItem(key) { return this.#store.has(key) ? this.#store.get(key) : null; }
  setItem(key, value) { this.#store.set(String(key), String(value)); }
  removeItem(key) { this.#store.delete(String(key)); }
}

const transpile = (path) => ts.transpileModule(readFileSync(new URL(path, import.meta.url), "utf8"), {
  compilerOptions: { module: ts.ModuleKind.CommonJS, target: ts.ScriptTarget.ES2022 },
}).outputText;
const source = transpile("../../../src/desktop/ui/features/updater/updaterController.ts");
const apiSource = transpile("../../../src/desktop/ui/features/updater/api.ts");

export function runtime({
  check = async () => null,
  install = async () => {},
  notify = async () => true,
  download = async () => {},
  backup = async () => {},
  restoreBackup = async () => ({}),
  cancelRestore = async () => {},
  rollbackPrepare = async () => {},
  rollbackInstall = async () => {},
  metered = false,
  preferences = {},
  initialStorage = {},
  channelInFile = null,
  keepChannel = async () => {},
  noteSwitch = async () => {},
  forgetSwitch = async () => {},
} = {}) {
  const subscribers = new Set();
  const windows = new Set();
  let prefs = storage.normalizeUpdatePreferences(preferences);
  let channel = null;
  const localStorage = new FakeStorage(initialStorage);
  let snapshot = {
    revision: 0, stage: "idle", operation: "upgrade", channel: null, nextVersion: "", notes: "", downloaded: 0, total: 0,
    detail: "", lastCheckedAt: null, lastAttemptAt: null, startedAt: Date.now() - 30_000, checkFailures: 0,
  };
  const calls = [];
  let switched = null;
  const putSwitchBack = () => {
    if (!switched) return;
    if (switched.toStable) channelInFile = switched.background;
    switched.undone = true;
  };
  const timers = [];
  const emit = (patch) => {
    snapshot = { ...snapshot, ...patch, revision: snapshot.revision + 1 };
    for (const fn of subscribers) fn({ payload: { ...snapshot } });
  };
  const sync = () => { for (const fn of windows) fn({ key: storage.UPDATE_PREFERENCES_KEY }); };
  const native = async (command, args) => {
    calls.push({ command, args });
    if (command === "updater_state") return { ...snapshot };
    if (command === "updater_notify") return notify(args);
    if (command === "updater_metered") return metered;
    if (command === "updater_keep_channel") {
      await keepChannel(args);
      const kept = channelInFile;
      channelInFile = args.channel;
      return kept;
    }
    if (command === "updater_rollback_switch") {
      await noteSwitch(args);
      switched = { ...args, background: channelInFile, undone: false };
      if (args.toStable) channelInFile = "stable";
      return null;
    }
    if (command === "updater_rollback_undo") {
      if (args.askedHere) putSwitchBack();
      if (!switched?.undone) return null;
      return { channel: switched.channel, skippedVersion: switched.skippedVersion };
    }
    if (command === "updater_rollback_undone") {
      await forgetSwitch();
      switched = null;
      return null;
    }
    if (command === "updater_download") {
      if (snapshot.stage !== "available") throw { code: "updater.busy", message: "busy" };
      emit({ stage: "downloading", downloaded: 0, total: 0 });
      try { await download(args); emit({ stage: "ready" }); }
      catch (error) { emit({ stage: "available", detail: String(error) }); throw error; }
      return;
    }
    if (command === "updater_check") {
      if (["checking", "downloading", "installing"].includes(snapshot.stage)) throw { code: "updater.busy", message: "busy" };
      emit({ stage: "checking", operation: "upgrade", lastAttemptAt: Date.now() });
      try {
        const found = await check(args);
        emit({ stage: found ? "available" : "latest", operation: "upgrade", nextVersion: found?.version ?? "", notes: found?.body ?? "",
          channel: args.channel, lastCheckedAt: Date.now(), checkFailures: 0, detail: "" });
        return found;
      } catch (error) {
        emit({ stage: "error", checkFailures: snapshot.checkFailures + 1, detail: String(error) });
        throw error;
      }
    }
    if (command === "updater_install") {
      if (snapshot.operation !== "upgrade" || args.expectedVersion !== snapshot.nextVersion || args.expectedChannel !== snapshot.channel) {
        throw { code: "updater.targetChanged", message: "target changed" };
      }
      emit({ stage: "downloading", downloaded: 0, total: 0 });
      try { await install(emit); emit({ stage: "done" }); }
      catch (error) { emit({ stage: "error", detail: String(error) }); throw error; }
      return;
    }
    if (command === "updater_rollback_prepare") {
      if (["checking", "downloading", "installing"].includes(snapshot.stage)) throw { code: "updater.busy", message: "busy" };
      emit({ stage: "downloading", operation: "rollback", nextVersion: args.targetVersion, notes: "", downloaded: 0, total: 0, detail: "" });
      try {
        await rollbackPrepare(args, emit);
        emit({ stage: "ready", operation: "rollback", nextVersion: args.targetVersion });
      } catch (error) {
        emit({ stage: "error", operation: "rollback", errorKind: "install", detail: String(error) });
        throw error;
      }
      return;
    }
    if (command === "updater_rollback_install") {
      if (snapshot.operation !== "rollback" || snapshot.stage !== "ready" || args.expectedVersion !== snapshot.nextVersion) {
        throw { code: "updater.targetChanged", message: "target changed" };
      }
      emit({ stage: "installing", operation: "rollback" });
      try {
        await rollbackInstall(args, emit);
        emit({ stage: "done", operation: "rollback" });
      } catch (error) {
        putSwitchBack();
        emit({ stage: "error", operation: "rollback", errorKind: "install", detail: String(error) });
        throw error;
      }
      return;
    }
    throw new Error(`Unexpected command ${command}`);
  };
  async function controller({ configured = true, version = "0.3.5", query = null, portable = false } = {}) {
    const exports = {};
    const handlers = new Map();
    const mocks = {
      "@tauri-apps/api/app": { getVersion: async () => version },
      "@tauri-apps/api/core": { Channel: class {}, isTauri: () => true, invoke: async (command, args) => {
        if (command === "updater_configured") return configured;
        if (command === "get_data_home") return { source: portable ? "portable" : "default" };
        if (command === "updater_state" && query) return query({ ...snapshot });
        return native(command, args);
      } },
      "@tauri-apps/api/event": { listen: async (event, fn) => {
        assert.equal(event, "updater-state-changed");
        subscribers.add(fn); return () => subscribers.delete(fn);
      } },
      "./storage": { ...storage,
        loadUpdateChannel: (current) => {
          const fromStore = localStorage.getItem(storage.CHANNEL_KEY);
          return storage.normalizeUpdateChannel(fromStore ?? channel, current);
        },
        pickedUpdateChannel: () => {
          const stored = localStorage.getItem(storage.CHANNEL_KEY);
          return stored === "stable" || stored === "beta" ? stored : null;
        },
        saveUpdateChannel: (next) => {
          channel = next;
          localStorage.setItem(storage.CHANNEL_KEY, next);
          sync();
        },
        loadUpdatePreferences: () => {
          const raw = localStorage.getItem(storage.UPDATE_PREFERENCES_KEY);
          if (raw !== null) {
            try { return storage.normalizeUpdatePreferences(JSON.parse(raw)); } catch {}
          }
          return prefs;
        },
        saveUpdatePreferences: (patch) => {
          const currentRaw = localStorage.getItem(storage.UPDATE_PREFERENCES_KEY);
          let base = prefs;
          if (currentRaw !== null) {
            try { base = storage.normalizeUpdatePreferences(JSON.parse(currentRaw)); } catch {}
          }
          prefs = { ...base, ...patch };
          localStorage.setItem(storage.UPDATE_PREFERENCES_KEY, JSON.stringify(prefs));
          sync();
          return prefs;
        },
      },
      "./checkSchedule": { nextUpdateCheckAt },
      "./rollback.ts": rollback,
      "../../lib/settings-backup/localSnapshot.ts": localSnapshot,
      "../../lib/settings-backup/storage.ts": settingsBackupStorage,
      "../../lib/settings-backup/rollbackHold.ts": rollbackHold,
      "../../lib/settings-backup/wholePage.ts": wholePage,
      "../../lib/settings-backup/api": {
        backupBeforeUpdate: async (toVersion, keepId = null) => {
          calls.push({ command: "update_backup_create", args: { toVersion, keepId } });
          return backup(toVersion);
        },
        prepareUpdateRollback: async (id, toVersion, current) => {
          calls.push({ command: "update_backup_restore", args: { id, toVersion, current: { ...current } } });
          return restoreBackup(id);
        },
        cancelUpdateBackupRestore: async () => {
          calls.push({ command: "update_backup_cancel_restore", args: {} });
          return cancelRestore();
        },
      },
      "../../i18n/nativeError.ts": { isNativeError },
    };
    const api = {};
    runInNewContext(apiSource, { exports: api, require: (name) => mocks[name] });
    mocks["./api"] = api;
    runInNewContext(source, {
      exports, require: (name) => { assert.ok(mocks[name], name); return mocks[name]; },
      console: { error() {} }, window: {
        localStorage,
        setTimeout: (fn) => timers.push(fn),
        addEventListener: (name, fn) => { handlers.set(name, fn); if (name === "storage") windows.add(fn); },
        removeEventListener: (name, fn) => { handlers.delete(name); if (name === "storage") windows.delete(fn); },
      },
    });
    await new Promise(setImmediate);
    return Object.assign(exports, { close: () => handlers.get("pagehide")?.() });
  }
  const runTimers = async () => {
    for (const fn of timers.splice(0)) fn();
    await new Promise(setImmediate);
  };
  return { controller, emit, calls, runTimers, putSwitchBack, prefs: () => {
    const raw = localStorage.getItem(storage.UPDATE_PREFERENCES_KEY);
    if (raw !== null) {
      try { return storage.normalizeUpdatePreferences(JSON.parse(raw)); } catch {}
    }
    return prefs;
  }, channel: () => localStorage.getItem(storage.CHANNEL_KEY) ?? channel, channelInFile: () => channelInFile, storage: localStorage, snapshot: () => ({ ...snapshot }),
    changePrefs: (patch) => { prefs = { ...prefs, ...patch }; localStorage.setItem(storage.UPDATE_PREFERENCES_KEY, JSON.stringify(prefs)); sync(); }, listenerCount: () => subscribers.size };
}
