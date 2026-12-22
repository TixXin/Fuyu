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
import { runtime } from "./updaterTestRuntime.mjs";

const entry = (version) => ({ version, date: "2026-12-01" });
const backup = (id, fromVersion, toVersion, createdAt = 1000) => ({
  id, fromVersion, toVersion, createdAt, size: 100, files: 2, skipped: [],
});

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
  const merged = mergeRollbackPreferences(restored, { skipVersion: "0.3.16-beta.12", switchToStable: true });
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
  const actions = native.calls
    .map((call) => call.command)
    .filter((name) => name !== "updater_state");
  assert.deepEqual(actions, [
    "update_backup_create",
    "updater_rollback_prepare",
    "update_backup_restore",
    "updater_rollback_install",
  ]);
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
  assert.equal(native.calls.filter((call) => call.command === "update_backup_cancel_restore").length, 1);
  assert.equal(app.getUpdateState().channel, "beta");
  assert.equal(app.getUpdateState().commandError.code, "updater.installFailed");
});

test("portable builds and out-of-range targets cannot start an in-app rollback", async () => {
  const portableNative = runtime();
  const portableApp = await portableNative.controller({ version: "0.3.16-beta.12", portable: true });
  assert.equal(await portableApp.rollbackToVersion("0.3.15"), false);
  assert.deepEqual(portableNative.calls.filter((call) => call.command !== "updater_state"), []);

  const normalNative = runtime();
  const normalApp = await normalNative.controller({ version: "0.3.16-beta.12" });
  assert.equal(await normalApp.rollbackToVersion("0.3.10"), false);
  assert.equal(await normalApp.rollbackToVersion("0.3.16-beta.12"), false);
  assert.deepEqual(normalNative.calls.filter((call) => call.command !== "updater_state"), []);
});
