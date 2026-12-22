import assert from "node:assert/strict";
import test from "node:test";
import { DEFAULT_UPDATE_PREFERENCES, normalizeUpdateChannel, normalizeUpdatePreferences } from "../../../src/desktop/ui/features/updater/storage.ts";
import { nextUpdateCheckAt } from "../../../src/desktop/ui/features/updater/checkSchedule.ts";
import { errorText } from "../../../src/desktop/ui/i18n/nativeError.ts";
import * as errors from "../../../src/desktop/ui/i18n/sections/errors.ts";
import { runtime } from "./updaterTestRuntime.mjs";

const hour = 3_600_000;
const schedule = (extra = {}) => ({ ...DEFAULT_UPDATE_PREFERENCES, checkIntervalHours: 6, stage: "latest", startedAt: 1000,
  lastCheckedAt: hour, lastAttemptAt: hour, checkFailures: 0, ...extra });

test("legacy preferences retain the switch, skipped version and successful timestamp", () => {
  assert.deepEqual(normalizeUpdatePreferences(undefined), DEFAULT_UPDATE_PREFERENCES);
  const old = normalizeUpdatePreferences({ autoCheck: false, skippedVersion: "0.3.1", lastCheckedAt: 5 });
  assert.deepEqual(old, { ...DEFAULT_UPDATE_PREFERENCES, autoCheck: false, skippedVersion: "0.3.1", lastCheckedAt: 5 });
  for (const value of [0, -1, 2, "6", NaN, Infinity]) {
    assert.equal(normalizeUpdatePreferences({ checkIntervalHours: value }).checkIntervalHours, 1);
  }
  for (const value of [1, 6, 12, 24]) assert.equal(normalizeUpdatePreferences({ checkIntervalHours: value }).checkIntervalHours, value);
  for (const value of [-1, Infinity, Date.now() + hour]) assert.equal(normalizeUpdatePreferences({ lastCheckedAt: value }).lastCheckedAt, null);
});

test("deadlines use the last successful check and one shared startup buffer", () => {
  for (const hours of [1, 6, 12, 24]) {
    assert.equal(nextUpdateCheckAt(schedule({ checkIntervalHours: hours }), hour), hour + hours * hour);
  }
  assert.equal(nextUpdateCheckAt(schedule({ lastCheckedAt: null }), hour), 21_000);
  assert.equal(nextUpdateCheckAt(schedule({ startedAt: hour - 1000 }), hour), hour * 7);
  assert.equal(nextUpdateCheckAt(schedule({ lastCheckedAt: null, startedAt: hour - 1000 }), hour), hour + 19_000);
  assert.equal(nextUpdateCheckAt(schedule({ startedAt: hour, lastCheckedAt: hour * 2 }), 500), 500);
});

test("a launch at sign-in waits five minutes before the first check, a manual launch twenty seconds", () => {
  assert.equal(nextUpdateCheckAt(schedule({ lastCheckedAt: null, launchedAtStartup: true }), hour), 1000 + 5 * 60_000);
  assert.equal(nextUpdateCheckAt(schedule({ lastCheckedAt: null, launchedAtStartup: false }), hour), 21_000);
  assert.equal(nextUpdateCheckAt(schedule({ launchedAtStartup: true }), hour), hour * 7);
  assert.equal(nextUpdateCheckAt(schedule({ stage: "error", checkFailures: 1, launchedAtStartup: true }), hour), hour + 60_000);
});

test("disabled and busy schedules pause, while available and skipped versions keep checking", () => {
  for (const stage of ["disabled", "checking", "downloading", "installing", "done"]) assert.equal(nextUpdateCheckAt(schedule({ stage }), hour), null);
  assert.equal(nextUpdateCheckAt(schedule({ autoCheck: false }), hour), null);
  assert.equal(nextUpdateCheckAt(schedule({ stage: "available", skippedVersion: "0.3.6" }), hour), hour * 7);
});

test("check failure retries back off without moving last-success time", () => {
  for (const [failures, delay] of [[1, 60_000], [2, 300_000], [3, 900_000], [4, 6 * hour]]) {
    assert.equal(nextUpdateCheckAt(schedule({ stage: "error", checkFailures: failures }), hour), hour + delay);
  }
  assert.equal(nextUpdateCheckAt(schedule({ checkFailures: 2 }), 500), 500);
});

test("background respects interval and switch, manual checking remains available", async () => {
  const native = runtime({ preferences: { autoCheck: false } });
  const app = await native.controller();
  await app.checkInBackground();
  await app.checkOnFirstVisit();
  assert.equal(native.calls.filter((c) => c.command === "updater_check").length, 0);
  await app.checkForUpdate();
  assert.equal(app.getUpdateState().stage, "latest");
  assert.equal(typeof native.prefs().lastCheckedAt, "number");
  app.setAutoCheck(true);
  await app.checkInBackground();
  assert.equal(native.calls.filter((c) => c.command === "updater_check").length, 1);
});

test("changes propagate between windows and stale snapshots cannot roll progress back", async () => {
  const native = runtime();
  const main = await native.controller();
  const settings = await native.controller();
  settings.setCheckInterval(12);
  assert.equal(main.getUpdateState().checkIntervalHours, 12);
  const stale = native.snapshot();
  native.emit({ stage: "downloading", downloaded: 60, total: 100 });
  main.applyUpdateSnapshot(stale);
  assert.equal(main.getUpdateState().downloaded, 60);
  assert.equal(settings.getUpdateState().downloaded, 60);
  settings.close();
  assert.equal(native.listenerCount(), 1);
  const reopened = await native.controller();
  assert.equal(reopened.getUpdateState().stage, "downloading");
  assert.equal(reopened.getUpdateState().downloaded, 60);
});

test("an event arriving before the initial query response wins", async () => {
  const native = runtime();
  const app = await native.controller({ query: async (old) => {
    native.emit({ stage: "available", nextVersion: "0.3.6", channel: "stable" });
    return old;
  } });
  assert.equal(app.getUpdateState().nextVersion, "0.3.6");
});

test("two window checks share busy state and a skipped version does not stop later checks", async () => {
  let finish;
  let version = "0.3.6";
  const native = runtime({ check: () => new Promise((resolve) => { finish = () => resolve({ version, body: "notes" }); }) });
  const main = await native.controller();
  const settings = await native.controller();
  const check = main.checkForUpdate();
  await new Promise(setImmediate);
  await settings.checkForUpdate();
  assert.equal(native.calls.filter((c) => c.command === "updater_check").length, 1);
  finish(); await check;
  settings.skipVersion(version);
  assert.equal(main.reminderVersion(main.getUpdateState()), null);
  version = "0.3.7";
  native.emit({ lastCheckedAt: Date.now() - 7 * hour });
  const next = main.checkInBackground();
  await new Promise(setImmediate);
  finish(); await next;
  assert.equal(main.reminderVersion(main.getUpdateState()), version);
});

test("notifications are opt-in, deduplicated after reopening, and failures retain badges", async () => {
  let notifications = 0;
  let allowed = true;
  const native = runtime({ check: async () => ({ version: "0.3.6" }), notify: async () => { notifications++; return allowed; } });
  const app = await native.controller();
  await app.checkForUpdate();
  await app.notifyAvailableUpdate("title", (v) => v);
  assert.equal(notifications, 0);
  app.setReminderMode("notification");
  await app.notifyAvailableUpdate("title", (v) => v);
  assert.equal(notifications, 1);
  const reopened = await native.controller();
  await reopened.notifyAvailableUpdate("title", (v) => v);
  assert.equal(notifications, 1);
  native.emit({ nextVersion: "0.3.7" }); allowed = false;
  await app.notifyAvailableUpdate("title", (v) => v);
  assert.equal(reopened.getUpdateState().notificationUnavailable, true);
  assert.equal(app.reminderVersion(app.getUpdateState()), "0.3.7");
  app.skipVersion("0.3.7");
  await app.notifyAvailableUpdate("title", (v) => v);
  assert.equal(notifications, 2);
});

test("explicit rendered install target is retained when the background candidate changes", async () => {
  const native = runtime({ check: async () => ({ version: "0.3.7" }) });
  const app = await native.controller();
  await app.checkForUpdate();
  await app.installUpdate("0.3.6", "stable");
  assert.equal(app.getUpdateState().commandError.code, "updater.targetChanged");
  assert.equal(app.getUpdateState().stage, "available");
});

test("installing backs up first and does not install when the backup fails", async () => {
  let fail = true;
  const native = runtime({
    check: async () => ({ version: "0.3.6" }),
    backup: async () => { if (fail) throw { code: "updateBackup.failed", message: "disk full" }; },
  });
  const app = await native.controller();
  await app.checkForUpdate();
  await app.installUpdate("0.3.6", "stable");
  assert.equal(app.getUpdateState().commandError.code, "updateBackup.failed");
  assert.equal(app.getUpdateState().backupFailed, "0.3.6");
  assert.equal(native.calls.some((call) => call.command === "updater_install"), false);
  fail = false;
  await app.installUpdate("0.3.6", "stable");
  const commands = native.calls.map((call) => call.command).filter((name) => name === "update_backup_create" || name === "updater_install");
  assert.deepEqual(commands.slice(-2), ["update_backup_create", "updater_install"]);
  assert.equal(app.getUpdateState().backupFailed, null);
  assert.equal(app.getUpdateState().stage, "done");
});

test("installing anyway skips the backup", async () => {
  const native = runtime({ check: async () => ({ version: "0.3.6" }), backup: async () => { throw "broken"; } });
  const app = await native.controller();
  await app.checkForUpdate();
  await app.installUpdate("0.3.6", "stable", { skipBackup: true });
  assert.equal(native.calls.some((call) => call.command === "update_backup_create"), false);
  assert.equal(app.getUpdateState().stage, "done");
});

test("failed checks retain successful time and candidate, then clear errors on retry", async () => {
  let fail = false;
  const native = runtime({ check: async () => { if (fail) throw "offline"; return { version: "0.3.6", body: "notes" }; } });
  const app = await native.controller();
  await app.checkForUpdate();
  const at = app.getUpdateState().lastCheckedAt;
  fail = true; await app.checkForUpdate();
  assert.equal(app.getUpdateState().lastCheckedAt, at);
  assert.equal(app.getUpdateState().nextVersion, "0.3.6");
  assert.equal(app.getUpdateState().checkFailures, 1);
  assert.ok(app.getUpdateState().nextCheckAt > Date.now());
  fail = false; await app.checkForUpdate();
  assert.equal(app.getUpdateState().commandError, null);
  assert.equal(app.getUpdateState().checkFailures, 0);
});

test("unconfigured builds cannot check and channel defaults retain beta opt-in", async () => {
  const native = runtime();
  const app = await native.controller({ configured: false });
  await app.checkForUpdate();
  assert.equal(app.getUpdateState().stage, "disabled");
  assert.equal(native.calls.length, 0);
  assert.equal(normalizeUpdateChannel(null, "0.3.5"), "stable");
  assert.equal(normalizeUpdateChannel(null, "0.3.5-beta.1"), "beta");
  assert.equal(normalizeUpdateChannel("stable", "0.3.5-beta.1"), "stable");
});

test("failed channel switch preserves stored channel", async () => {
  const channels = [];
  const native = runtime({ check: async ({ channel }) => {
    channels.push(channel);
    if (channel === "beta") throw "offline";
    return null;
  } });
  const app = await native.controller();
  await app.checkForUpdate();
  await app.setUpdateChannel("beta");
  assert.equal(app.getUpdateState().channel, "stable");
  assert.deepEqual(channels, ["stable", "beta"]);
});

test("update checks leave the proxy to Rust", async () => {
  const native = runtime();
  const app = await native.controller();
  await app.checkForUpdate();
  const checks = native.calls.filter((c) => c.command === "updater_check");
  assert.equal(checks.length, 1);
  assert.deepEqual({ ...checks[0].args }, { channel: "stable" });
  assert.equal(native.calls.some((c) => c.command === "get_updater_proxy"), false);
});

test("new installs check every hour and download updates in the background by default", () => {
  assert.equal(DEFAULT_UPDATE_PREFERENCES.checkIntervalHours, 1);
  assert.equal(DEFAULT_UPDATE_PREFERENCES.autoUpdate, "download");
  assert.equal(normalizeUpdatePreferences({ checkIntervalHours: 6 }).checkIntervalHours, 6);
  assert.equal(normalizeUpdatePreferences({ autoUpdate: "install" }).autoUpdate, "install");
  assert.equal(normalizeUpdatePreferences({ autoUpdate: "always" }).autoUpdate, "download");
});

test("a found update downloads once in the background, but not when off, skipped or metered", async () => {
  const found = async () => ({ version: "0.3.6", body: "" });
  const fresh = runtime({ check: found });
  const window = await fresh.controller();
  await window.checkForUpdate();
  assert.equal(await window.downloadInBackground(), true);
  assert.equal(fresh.snapshot().stage, "ready");
  assert.equal(await window.downloadInBackground(), false);
  assert.equal(fresh.calls.filter((call) => call.command === "updater_download").length, 1);

  for (const [label, options] of [
    ["off", { preferences: { autoUpdate: "off" } }],
    ["skipped", { preferences: { skippedVersion: "0.3.6" } }],
    ["metered", { metered: true }],
  ]) {
    const held = runtime({ check: found, ...options });
    const other = await held.controller();
    await other.checkForUpdate();
    assert.equal(await other.downloadInBackground(), false, label);
    assert.equal(held.snapshot().stage, "available", label);
  }
});

test("the island's download-on-available listener does not re-enter itself", async () => {
  const failing = async () => { throw new Error("offline"); };
  for (const [label, options, downloads, stage] of [
    ["auto", {}, 1, "ready"],
    ["off", { preferences: { autoUpdate: "off" } }, 0, "available"],
    ["failed", { download: failing }, 1, "available"],
  ]) {
    const native = runtime({ check: async () => ({ version: "0.3.6", body: "" }), ...options });
    const app = await native.controller();
    let runs = 0;
    const pending = [];
    app.subscribeToUpdate(() => {
      if (app.getUpdateState().stage !== "available" || ++runs > 50) return;
      pending.push(app.downloadInBackground());
    });
    await app.checkInBackground();
    await app.notifyAvailableUpdate("title", (version) => version);
    while (pending.length) await pending.shift();
    assert.ok(runs <= 10, `${label}: ${runs} runs`);
    assert.equal(native.calls.filter((call) => call.command === "updater_download").length, downloads, label);
    assert.equal(native.snapshot().stage, stage, label);
  }
});

test("a failed background download is not retried in the same run and stays installable", async () => {
  const failing = runtime({ check: async () => ({ version: "0.3.6", body: "" }), download: async () => { throw new Error("offline"); } });
  const window = await failing.controller();
  await window.checkForUpdate();
  assert.equal(await window.downloadInBackground(), false);
  assert.equal(failing.snapshot().stage, "available");
  assert.equal(window.getUpdateState().commandError, null);
  assert.equal(await window.downloadInBackground(), false);
  assert.equal(failing.calls.filter((call) => call.command === "updater_download").length, 1);
});

test("the portable version checks for updates but never downloads or installs them", async () => {
  const native = runtime({ check: async () => ({ version: "0.3.6", body: "" }), preferences: { autoUpdate: "install" } });
  const app = await native.controller({ portable: true });
  assert.equal(app.getUpdateState().portable, true);
  await app.checkForUpdate();
  assert.equal(app.getUpdateState().stage, "available");
  assert.equal(await app.downloadInBackground(), false);
  await app.installUpdate("0.3.6", "stable");
  assert.equal(app.getUpdateState().stage, "available");
  assert.deepEqual(native.calls.filter((c) => ["updater_download", "updater_install", "update_backup_create"].includes(c.command)), []);
  assert.equal((await native.controller()).getUpdateState().portable, false);
});

test("storage errors from update and rollback downloads preserve code and args through to localized UI text", async () => {
  const storageError = (version) => ({
    code: "download.storage",
    args: { what: `Fuyu ${version}`, tried: "GitHub" },
    detail: "GitHub: No space left on device",
    message: `Could not save Fuyu ${version} to disk.`,
  });
  const native = runtime({
    check: async () => ({ version: "0.3.16" }),
    install: async () => { throw storageError("0.3.16"); },
    rollbackPrepare: async ({ targetVersion }) => { throw storageError(targetVersion); },
  });
  const app = await native.controller({ version: "0.3.15" });
  await app.checkForUpdate();
  await app.installUpdate("0.3.16", "stable", { skipBackup: true });
  assert.equal(app.getUpdateState().commandError?.code, "download.storage");
  assert.deepEqual(app.getUpdateState().commandError?.args, { what: "Fuyu 0.3.16", tried: "GitHub" });
  assert.equal(
    errorText(app.getUpdateState().commandError, { errors: errors.zhCN }),
    "Fuyu 0.3.16 写不进磁盘，请看看磁盘空间够不够、文件夹能不能写：GitHub: No space left on device",
  );

  assert.equal(await app.rollbackToVersion("0.3.14", { skipBackup: true }), false);
  assert.equal(app.getUpdateState().commandError?.code, "download.storage");
  assert.deepEqual(app.getUpdateState().commandError?.args, { what: "Fuyu 0.3.14", tried: "GitHub" });
  assert.equal(
    errorText(app.getUpdateState().commandError, { errors: errors.zhCN }),
    "Fuyu 0.3.14 写不进磁盘，请看看磁盘空间够不够、文件夹能不能写：GitHub: No space left on device",
  );
});
