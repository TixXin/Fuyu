import assert from "node:assert/strict";
import test from "node:test";
import {
  canRollbackTo,
  findMatchingBackup,
  findPreviousVersionBackup,
  mergeRollbackPreferences,
  MIN_ROLLBACK_VERSION,
  recentRollbackVersions,
} from "../../../src/desktop/ui/features/updater/rollback.ts";
import { CHANNEL_KEY, UPDATE_PREFERENCES_KEY } from "../../../src/desktop/ui/features/updater/storage.ts";
import { createSettingsClient } from "../../../src/desktop/ui/lib/settings-backup/settingsClient.ts";
import { fileKeys, fingerprint, settingsFileText, settingsToApply } from "../../../src/desktop/ui/lib/settings-backup/settingsFile.ts";
import { SETTINGS_FILE_SYNCED_KEY, SETTINGS_FILE_SYNCED_KEYS_KEY, watchOwnWrites } from "../../../src/desktop/ui/lib/settings-backup/storage.ts";
import { errorText } from "../../../src/desktop/ui/i18n/nativeError.ts";
import * as errors from "../../../src/desktop/ui/i18n/sections/errors.ts";
import { runtime } from "./updaterTestRuntime.mjs";

const entry = (version) => ({ version, date: "2026-12-01" });
const backup = (id, fromVersion, toVersion, createdAt = 1000) => ({
  id, fromVersion, toVersion, createdAt, size: 100, files: 2, skipped: [],
});

const changesSomething = ({ command, args }) => command !== "updater_state" && !(command === "updater_rollback_undo" && !args.askedHere);

test("canRollbackTo only accepts versions strictly older than current and not below the safety floor", () => {
  assert.equal(canRollbackTo("0.3.16-beta.11", "0.3.16-beta.12"), true);
  assert.equal(canRollbackTo("0.3.15", "0.3.16-beta.12"), true);
  assert.equal(canRollbackTo(MIN_ROLLBACK_VERSION, "0.3.16"), true);
  assert.equal(canRollbackTo("0.3.16", "0.3.16"), false);
  assert.equal(canRollbackTo("0.3.17", "0.3.16"), false);
  assert.equal(canRollbackTo("0.3.10", "0.3.16"), false);
  assert.equal(canRollbackTo("not-a-version", "0.3.16"), false);
});

test("recentRollbackVersions keeps recent builds and the latest stable releases when deep into a beta series", () => {
  const releases = [
    "0.3.10", "0.3.11", "0.3.12", "0.3.13", "0.3.14", "0.3.15",
    "0.3.16-beta.1", "0.3.16-beta.2", "0.3.16-beta.3", "0.3.16-beta.4",
    "0.3.16-beta.5", "0.3.16-beta.6", "0.3.16-beta.7", "0.3.16-beta.8",
    "0.3.16-beta.9", "0.3.16-beta.10", "0.3.16-beta.11", "0.3.16-beta.12",
  ].map(entry);
  assert.deepEqual(recentRollbackVersions(releases, "0.3.16-beta.12"), [
    "0.3.16-beta.11",
    "0.3.16-beta.10",
    "0.3.16-beta.9",
    "0.3.16-beta.8",
    "0.3.16-beta.7",
    "0.3.15",
    "0.3.14",
  ]);
});

test("backup pickers ignore sync snapshots and prefer the direct predecessor of the running build", () => {
  const backups = [
    backup("pre-update-sync", "0.3.16-beta.12", "sync", 4000),
    backup("pre-update-old", "0.3.14", "0.3.15", 3000),
    backup("pre-update-prev", "0.3.16-beta.11", "0.3.16-beta.12", 2000),
    backup("pre-update-too-old", "0.3.10", "0.3.11", 1000),
  ];
  assert.equal(findPreviousVersionBackup(backups, "0.3.16-beta.12")?.id, "pre-update-prev");
  assert.equal(findMatchingBackup(backups, "0.3.14")?.id, "pre-update-old");
  assert.equal(findMatchingBackup(backups, "0.3.16-beta.12"), null);
});

test("mergeRollbackPreferences preserves the skipped current version and optional stable switch inside restored snapshots", () => {
  const restored = {
    "fuyu-settings": "{\"opacity\":90}",
    [UPDATE_PREFERENCES_KEY]: JSON.stringify({ autoCheck: true, skippedVersion: null, autoUpdate: "install" }),
    [CHANNEL_KEY]: "beta",
  };
  const merged = mergeRollbackPreferences(restored, { targetVersion: "0.3.15", skipVersion: "0.3.16-beta.12", switchToStable: true });
  assert.equal(merged["fuyu-settings"], "{\"opacity\":90}");
  assert.equal(merged[CHANNEL_KEY], "stable");
  assert.equal(JSON.parse(merged[UPDATE_PREFERENCES_KEY]).skippedVersion, "0.3.16-beta.12");
  assert.equal(JSON.parse(merged[UPDATE_PREFERENCES_KEY]).autoUpdate, "install");
});

test("rollback backs up current data, verifies download before mutating local state, and keeps skippedVersion when restoring backup", async () => {
  const native = runtime({
    initialStorage: { "fuyu-settings": "{\"v\":\"new\"}" },
    restoreBackup: async () => ({
      "fuyu-settings": "{\"v\":\"old\"}",
      [UPDATE_PREFERENCES_KEY]: JSON.stringify({ autoCheck: true, skippedVersion: null }),
      [CHANNEL_KEY]: "beta",
    }),
  });
  const app = await native.controller({ version: "0.3.16-beta.12" });
  const ok = await app.rollbackToVersion("0.3.15", {
    restoreBackupId: "pre-update-0.3.15-20261201-100000",
    switchToStable: true,
  });
  assert.equal(ok, true);
  const actions = native.calls.filter(changesSomething).map((call) => call.command);
  assert.deepEqual(actions, [
    "update_backup_create",
    "updater_rollback_prepare",
    "update_backup_restore",
    "updater_rollback_install",
  ]);
  assert.equal(
    native.calls.find((call) => call.command === "update_backup_create").args.keepId,
    "pre-update-0.3.15-20261201-100000",
    "the backup about to be restored is not cleared to make room",
  );
  assert.equal(native.storage.getItem("fuyu-settings"), "{\"v\":\"old\"}");
  assert.equal(native.prefs().skippedVersion, "0.3.16-beta.12");
  assert.equal(native.channel(), "stable");
  assert.equal(app.getUpdateState().stage, "done");
  assert.equal(app.getUpdateState().operation, "rollback");
  assert.equal(app.reminderVersion(app.getUpdateState()), null);
});

test("a failed rollback download leaves local preferences and backups untouched", async () => {
  const native = runtime({
    initialStorage: { "fuyu-settings": "{\"v\":\"current\"}" },
    rollbackPrepare: async () => { throw { code: "updater.rollbackUnavailable", message: "missing" }; },
  });
  const app = await native.controller({ version: "0.3.16-beta.12" });
  const ok = await app.rollbackToVersion("0.3.15", {
    restoreBackupId: "pre-update-0.3.15-20261201-100000",
    switchToStable: true,
  });
  assert.equal(ok, false);
  assert.equal(native.calls.some((call) => call.command === "update_backup_restore"), false);
  assert.equal(native.calls.some((call) => call.command === "updater_rollback_install"), false);
  assert.equal(native.prefs().skippedVersion, null);
  assert.equal(native.storage.getItem("fuyu-settings"), "{\"v\":\"current\"}");
  assert.equal(app.getUpdateState().commandError.code, "updater.rollbackUnavailable");
});

test("a rollback whose installer fails puts the settings back and forgets the pending restore", async () => {
  const current = {
    "fuyu-settings": "{\"v\":\"current\"}",
    "fuyu-setting-presets": "[]",
    [UPDATE_PREFERENCES_KEY]: JSON.stringify({ autoCheck: true, skippedVersion: null }),
    [CHANNEL_KEY]: "beta",
  };
  const native = runtime({
    initialStorage: current,
    restoreBackup: async () => ({ "fuyu-settings": "{\"v\":\"old\"}" }),
    rollbackInstall: async () => { throw { code: "updater.installFailed", message: "disk full" }; },
  });
  const app = await native.controller({ version: "0.3.16-beta.12" });
  for (const restoreBackupId of ["pre-update-0.3.15-20261201-100000", null]) {
    assert.equal(await app.rollbackToVersion("0.3.15", { restoreBackupId, switchToStable: true }), false);
    for (const [key, value] of Object.entries(current)) assert.equal(native.storage.getItem(key), value, key);
  }
  assert.equal(app.getUpdateState().channel, "beta");
  assert.equal(app.getUpdateState().commandError.code, "updater.installFailed");
});

test("a failed rollback never writes the old backup to settings.json through settingsClient", async () => {
  const currentSettings = {
    "fuyu-settings": "{\"v\":\"current\"}",
    [UPDATE_PREFERENCES_KEY]: JSON.stringify({ autoCheck: true, skippedVersion: null }),
  };
  let fileText = settingsFileText(currentSettings, new Date(0));
  const synced = fingerprint(currentSettings);
  const saves = [];
  let diskFull = false;
  const timers = new Map();
  let nextTimer = 1;
  const elapseTimers = async () => {
    for (const [id, callback] of [...timers]) {
      timers.delete(id);
      callback();
    }
    for (let turn = 0; turn < 5; turn += 1) await new Promise(setImmediate);
  };

  let client;
  const native = runtime({
    initialStorage: {
      ...currentSettings,
      [SETTINGS_FILE_SYNCED_KEY]: synced,
      [CHANNEL_KEY]: "beta",
    },
    restoreBackup: async () => ({
      "fuyu-settings": "{\"v\":\"old\"}",
      [UPDATE_PREFERENCES_KEY]: JSON.stringify({ autoCheck: false, skippedVersion: null, lastCheckedAt: 1_000 }),
      [SETTINGS_FILE_SYNCED_KEY]: "old-fingerprint",
    }),
    rollbackInstall: async () => {
      await elapseTimers();
      diskFull = true;
      throw { code: "updater.installFailed", message: "disk full" };
    },
  });

  const previousWindow = globalThis.window;
  const storagePrototype = Object.getPrototypeOf(native.storage);
  const { setItem: originalSetItem, removeItem: originalRemoveItem } = storagePrototype;
  globalThis.window = { localStorage: native.storage };
  try {
    const makeClient = () => createSettingsClient({
      read: (key) => native.storage.getItem(key),
      write: (keys, removed) => {
        for (const [key, value] of Object.entries(keys)) native.storage.setItem(key, value);
        for (const key of removed) native.storage.removeItem(key);
      },
      readFile: async () => fileText,
      save: async (changes) => {
        if (diskFull) throw new Error("disk full");
        saves.push(changes);
        const next = { ...fileKeys(fileText) };
        for (const { key, after } of changes) {
          if (after === null) delete next[key];
          else next[key] = after;
        }
        fileText = settingsFileText(next, new Date(0));
        return next;
      },
      keepOriginal: async () => {},
      readSynced: () => native.storage.getItem(SETTINGS_FILE_SYNCED_KEY),
      readSyncedKeys: () => native.storage.getItem(SETTINGS_FILE_SYNCED_KEYS_KEY),
      saveSynced: (print, keys) => {
        native.storage.setItem(SETTINGS_FILE_SYNCED_KEYS_KEY, keys);
        native.storage.setItem(SETTINGS_FILE_SYNCED_KEY, print);
      },
      setTimer: (callback) => { timers.set(nextTimer, callback); return nextTimer++; },
      clearTimer: (id) => timers.delete(id),
    });
    client = makeClient();
    watchOwnWrites(client.onOwnWrite);

    const app = await native.controller({ version: "0.3.16-beta.12" });
    await app.checkForUpdate();
    await elapseTimers();
    const settledFile = fileText;
    saves.length = 0;
    assert.equal(await app.rollbackToVersion("0.3.15", {
      restoreBackupId: "pre-update-0.3.15-20261201-100000",
      switchToStable: true,
    }), false);
    await elapseTimers();

    assert.deepEqual(saves, []);
    assert.equal(fileText, settledFile);

    const restarted = makeClient();
    await restarted.start();
    assert.equal(native.storage.getItem("fuyu-settings"), "{\"v\":\"current\"}");
    assert.equal(native.prefs().autoCheck, true);
  } finally {
    storagePrototype.setItem = originalSetItem;
    storagePrototype.removeItem = originalRemoveItem;
    if (previousWindow === undefined) delete globalThis.window;
    else globalThis.window = previousWindow;
  }
});

test("a failure to clear the pending restore marker is surfaced instead of swallowed", async () => {
  const native = runtime({
    initialStorage: { "fuyu-settings": "{\"v\":\"current\"}", [CHANNEL_KEY]: "beta" },
    restoreBackup: async () => ({ "fuyu-settings": "{\"v\":\"old\"}" }),
    rollbackInstall: async () => { throw { code: "updater.installFailed", message: "cancelled" }; },
    cancelRestore: async () => {
      throw {
        code: "updateBackup.cancelFailed",
        detail: "Access is denied",
        message: "Could not clear the pending backup restore.",
      };
    },
  });
  const app = await native.controller({ version: "0.3.16-beta.12" });
  assert.equal(await app.rollbackToVersion("0.3.15", {
    restoreBackupId: "pre-update-0.3.15-20261201-100000",
    switchToStable: true,
  }), false);
  assert.equal(native.storage.getItem("fuyu-settings"), "{\"v\":\"current\"}");
  assert.equal(app.getUpdateState().commandError?.code, "updateBackup.cancelFailed");
  assert.match(errorText(app.getUpdateState().commandError, { errors: errors.zhCN }), /下次启动.*旧备份/);
});

test("retrying while the old marker is still held keeps saying that it could not be cleared", async () => {
  const native = runtime({
    initialStorage: { "fuyu-settings": "{\"v\":\"current\"}" },
    restoreBackup: async () => { throw { code: "updateBackup.failed", message: "held" }; },
    cancelRestore: async () => { throw { code: "updateBackup.cancelFailed", message: "held" }; },
  });
  const app = await native.controller({ version: "0.4.1" });
  assert.equal(await app.rollbackToVersion("0.4.0", { restoreBackupId: "pre-update-0.4.0-20261201-100000" }), false);
  assert.equal(app.getUpdateState().commandError?.code, "updateBackup.cancelFailed");
  assert.equal(native.storage.getItem("fuyu-settings"), "{\"v\":\"current\"}");
});

test("going back without a backup first clears a restore left over from an earlier try", async () => {
  const native = runtime();
  const app = await native.controller({ version: "0.4.1" });
  assert.equal(await app.rollbackToVersion("0.4.0", { restoreBackupId: null }), true);
  const actions = native.calls.filter(changesSomething).map((call) => call.command);
  assert.deepEqual(actions, [
    "update_backup_create", "updater_rollback_prepare", "update_backup_cancel_restore", "updater_rollback_switch",
    "updater_rollback_install",
  ]);
});

test("going back without a backup stops when a leftover restore cannot be cleared", async () => {
  const native = runtime({
    cancelRestore: async () => { throw { code: "updateBackup.cancelFailed", message: "held" }; },
  });
  const app = await native.controller({ version: "0.4.1" });
  assert.equal(await app.rollbackToVersion("0.4.0", { restoreBackupId: null }), false);
  assert.equal(native.calls.some((call) => call.command === "updater_rollback_install"), false);
  assert.equal(app.getUpdateState().commandError?.code, "updateBackup.cancelFailed");
  assert.equal(native.prefs().skippedVersion, null);
});

test("what was written while the installer downloaded is kept for a rollback that does not finish", async () => {
  const native = runtime({
    initialStorage: { "fuyu-daily-widgets": "before" },
    rollbackPrepare: async () => { native.storage.setItem("fuyu-daily-widgets", "written while downloading"); },
  });
  const app = await native.controller({ version: "0.4.1" });
  await app.rollbackToVersion("0.4.0", { restoreBackupId: "pre-update-0.4.0-20261201-100000", skipBackup: true });
  const { args } = native.calls.find((call) => call.command === "update_backup_restore");
  assert.equal(args.toVersion, "0.4.0");
  assert.equal(args.current["fuyu-daily-widgets"], "written while downloading");
});

test("going back with a backup of only the settings leaves daily widgets and migration marks alone", async () => {
  const page = { "fuyu-daily-widgets": "{\"water\":3}", "fuyu-glass-backdrop-default-v1": "1" };
  const native = runtime({
    initialStorage: { ...page, "fuyu-locale": "\"zh-CN\"", [SETTINGS_FILE_SYNCED_KEY]: "2:now" },
    restoreBackup: async () => ({ "fuyu-locale": "\"en\"" }),
  });
  const app = await native.controller({ version: "0.4.1" });
  assert.equal(await app.rollbackToVersion("0.4.0", { restoreBackupId: "pre-update-0.4.0-20261201-100000", skipBackup: true }), true);
  for (const [key, value] of Object.entries(page)) assert.equal(native.storage.getItem(key), value);
  assert.equal(native.storage.getItem("fuyu-locale"), "\"en\"");
  assert.notEqual(native.storage.getItem(SETTINGS_FILE_SYNCED_KEY), "2:now");
});

test("the channel kept from now does not make an older version doubt the settings file of the backup", async () => {
  const snapshot = { "fuyu-locale": "\"en\"" };
  const native = runtime({ initialStorage: { "fuyu-locale": "\"zh-CN\"", "fuyu-update-channel": "beta" }, restoreBackup: async () => ({ ...snapshot }) });
  const app = await native.controller({ version: "0.4.1" });
  assert.equal(await app.rollbackToVersion("0.4.0-beta.1", { restoreBackupId: "pre-update-0.4.0-beta.1-20261201-100000", skipBackup: true }), true);
  const alone = mergeRollbackPreferences(snapshot, { targetVersion: "0.4.0-beta.1", skipVersion: "0.4.1", switchToStable: false });
  assert.equal(native.storage.getItem(SETTINGS_FILE_SYNCED_KEY), alone[SETTINGS_FILE_SYNCED_KEY]);
  assert.equal(native.storage.getItem("fuyu-update-channel"), "beta");
});

test("going back with a backup without any setting keeps the settings and still skips the version just left", async () => {
  const native = runtime({
    initialStorage: { "fuyu-locale": "\"zh-CN\"", "fuyu-daily-widgets": "{}", [SETTINGS_FILE_SYNCED_KEY]: "2:now" },
    restoreBackup: async () => ({}),
  });
  const app = await native.controller({ version: "0.4.1" });
  assert.equal(await app.rollbackToVersion("0.4.0", { restoreBackupId: "pre-update-0.4.0-20261201-100000", skipBackup: true }), true);
  assert.equal(native.storage.getItem("fuyu-locale"), "\"zh-CN\"");
  assert.equal(native.storage.getItem(SETTINGS_FILE_SYNCED_KEY), "2:now");
  assert.equal(native.prefs().skippedVersion, "0.4.1");
});

test("the version just left stays skipped when the backup came from an install in the background", () => {
  const settings = {
    "fuyu-settings": "{\"v\":\"old\"}",
    [UPDATE_PREFERENCES_KEY]: JSON.stringify({ autoCheck: true, skippedVersion: null }),
  };
  const merged = mergeRollbackPreferences(settings, { targetVersion: "0.4.0-beta.3", skipVersion: "0.4.1", switchToStable: false });
  const settingsJson = fileKeys(settingsFileText(settings, new Date(0)));
  assert.equal(settingsToApply(settingsJson, merged[SETTINGS_FILE_SYNCED_KEY] ?? null), null, "the older version keeps what is in localStorage");
  assert.equal(JSON.parse(merged[UPDATE_PREFERENCES_KEY]).skippedVersion, "0.4.1");

  const own = mergeRollbackPreferences({ ...settings, [SETTINGS_FILE_SYNCED_KEY]: "its-own" }, { targetVersion: "0.4.0-beta.3", skipVersion: "0.4.1", switchToStable: false });
  assert.equal(own[SETTINGS_FILE_SYNCED_KEY], "its-own");
});

test("portable builds and out-of-range targets cannot start an in-app rollback", async () => {
  const portableNative = runtime();
  const portableApp = await portableNative.controller({ version: "0.3.16-beta.12", portable: true });
  assert.equal(await portableApp.rollbackToVersion("0.3.15"), false);
  assert.deepEqual(portableNative.calls.filter(changesSomething), []);

  const normalNative = runtime();
  const normalApp = await normalNative.controller({ version: "0.3.16-beta.12" });
  assert.equal(await normalApp.rollbackToVersion("0.3.10"), false);
  assert.equal(await normalApp.rollbackToVersion("0.3.16-beta.12"), false);
  assert.deepEqual(normalNative.calls.filter(changesSomething), []);
});
