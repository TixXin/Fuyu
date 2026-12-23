import assert from "node:assert/strict";
import test from "node:test";
import { CHANNEL_KEY, UPDATE_PREFERENCES_KEY } from "../../../src/desktop/ui/features/updater/storage.ts";
import { runtime } from "./updaterTestRuntime.mjs";

const NEVER_ANSWERS = () => new Promise(() => {});
const UNDO = "fuyu-rollback-undo";
const RUNNING = "0.4.1-beta.2";

function goingBack(channel, options = {}) {
  const native = runtime({
    initialStorage: {
      ...(channel === null ? {} : { [CHANNEL_KEY]: channel }),
      [UPDATE_PREFERENCES_KEY]: JSON.stringify({ skippedVersion: "0.4.1-beta.3", lastCheckedAt: 1000 }),
    },
    channelInFile: channel,
    rollbackInstall: NEVER_ANSWERS,
    ...options,
  });
  return native;
}

async function closeTheWindowWhileInstalling(native) {
  const settings = await native.controller({ version: RUNNING });
  void settings.rollbackToVersion("0.4.0", { restoreBackupId: null, switchToStable: true });
  await new Promise((resolve) => setTimeout(resolve, 0));
  assert.equal(native.snapshot().stage, "installing");
  assert.equal(native.storage.getItem(CHANNEL_KEY), "stable");
  settings.close();
}

const choices = (native) => ({
  page: native.storage.getItem(CHANNEL_KEY),
  background: native.channelInFile(),
  skipped: JSON.parse(native.storage.getItem(UPDATE_PREFERENCES_KEY)).skippedVersion,
});

test("an install that fails after the settings window was closed gives the channel back in a window that is still open", async () => {
  const native = goingBack("beta");
  const island = await native.controller({ version: RUNNING });
  await closeTheWindowWhileInstalling(native);
  native.emit({ stage: "error", operation: "rollback", errorKind: "install", detail: "cancelled" });
  await new Promise(setImmediate);
  assert.deepEqual(choices(native), { page: "beta", background: "beta", skipped: "0.4.1-beta.3" });
  assert.equal(island.getUpdateState().channel, "beta");
  assert.equal(native.storage.getItem(UNDO), null);
});

test("cancelling the installer after the island quit gives the channel back at the next start", async () => {
  for (const channel of ["beta", null]) {
    const native = goingBack(channel);
    await closeTheWindowWhileInstalling(native);
    native.emit({ stage: "idle", operation: "upgrade", nextVersion: "" });
    await native.controller({ version: RUNNING });
    assert.deepEqual(choices(native), { page: channel, background: channel, skipped: "0.4.1-beta.3" });
  }
});

test("a window opened while the installer is still running changes nothing", async () => {
  const native = goingBack("beta");
  await closeTheWindowWhileInstalling(native);
  await native.controller({ version: RUNNING });
  assert.deepEqual(choices(native), { page: "stable", background: "stable", skipped: RUNNING });
  assert.notEqual(native.storage.getItem(UNDO), null);
});

test("after going back worked, neither the older version nor a later upgrade gets the old channel", async () => {
  for (const [version, checkedAt] of [["0.4.0", 1000], ["0.4.1", 1000], [RUNNING, 2000]]) {
    const native = goingBack("beta");
    await closeTheWindowWhileInstalling(native);
    const saved = JSON.parse(native.storage.getItem(UPDATE_PREFERENCES_KEY));
    native.storage.setItem(UPDATE_PREFERENCES_KEY, JSON.stringify({ ...saved, lastCheckedAt: checkedAt }));
    native.emit({ stage: "idle", operation: "upgrade", nextVersion: "" });
    await native.controller({ version });
    assert.deepEqual(choices(native), { page: "stable", background: "stable", skipped: RUNNING }, `${version} ${checkedAt}`);
    assert.equal(native.storage.getItem(UNDO), null);
  }
});

test("a failure the settings page sees itself leaves nothing to undo later", async () => {
  const native = goingBack("beta", { rollbackInstall: async () => { throw { code: "updater.installFailed", message: "cancelled" }; } });
  const settings = await native.controller({ version: RUNNING });
  assert.equal(await settings.rollbackToVersion("0.4.0", { restoreBackupId: null, switchToStable: true }), false);
  assert.deepEqual(choices(native), { page: "beta", background: "beta", skipped: "0.4.1-beta.3" });
  assert.equal(native.storage.getItem(UNDO), null);
});
