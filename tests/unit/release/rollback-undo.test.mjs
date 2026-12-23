import assert from "node:assert/strict";
import test from "node:test";
import { CHANNEL_KEY, UPDATE_PREFERENCES_KEY } from "../../../src/desktop/ui/features/updater/storage.ts";
import { runtime } from "./updaterTestRuntime.mjs";

const RUNNING = "0.4.1-beta.2";

function goingBack(channel, rollbackInstall = () => new Promise(() => {}), more = {}) {
  return runtime({
    ...more,
    initialStorage: {
      ...(channel === null ? {} : { [CHANNEL_KEY]: channel }),
      [UPDATE_PREFERENCES_KEY]: JSON.stringify({ skippedVersion: "0.4.1-beta.3", lastCheckedAt: 1000 }),
    },
    channelInFile: channel,
    rollbackInstall,
  });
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

test("a window left open gets the channel back when the install fails after the settings window was closed", async () => {
  const native = goingBack("beta");
  const island = await native.controller({ version: RUNNING });
  await closeTheWindowWhileInstalling(native);
  native.putSwitchBack();
  native.emit({ stage: "error", operation: "rollback", errorKind: "install", detail: "cancelled" });
  await new Promise(setImmediate);
  assert.deepEqual(choices(native), { page: "beta", background: "beta", skipped: "0.4.1-beta.3" });
  assert.equal(island.getUpdateState().channel, "beta");
});

test("a page opened long after a cancelled installer still gets the channel back, also when updates were checked meanwhile", async () => {
  for (const channel of ["beta", null]) {
    const native = goingBack(channel);
    await closeTheWindowWhileInstalling(native);
    native.putSwitchBack();
    native.emit({ stage: "latest", operation: "upgrade", nextVersion: "", lastCheckedAt: 9000 });
    await native.controller({ version: RUNNING });
    assert.deepEqual(choices(native), { page: channel, background: channel, skipped: "0.4.1-beta.3" });
  }
});

test("a window opened while the installer is still running changes nothing", async () => {
  const native = goingBack("beta");
  await closeTheWindowWhileInstalling(native);
  await native.controller({ version: RUNNING });
  assert.deepEqual(choices(native), { page: "stable", background: "stable", skipped: RUNNING });
});

test("a failure the settings page sees itself puts everything back once", async () => {
  const native = goingBack("beta", async () => { throw { code: "updater.installFailed", message: "cancelled" }; });
  const settings = await native.controller({ version: RUNNING });
  assert.equal(await settings.rollbackToVersion("0.4.0", { restoreBackupId: null, switchToStable: true }), false);
  assert.deepEqual(choices(native), { page: "beta", background: "beta", skipped: "0.4.1-beta.3" });
  assert.equal(await native.controller({ version: RUNNING }).then((app) => app.getUpdateState().channel), "beta");
});

test("what the user picks after going back failed stays when the note could not be removed at first", async () => {
  for (const pick of [(app) => app.setUpdateChannel("stable"), (app) => app.skipVersion("0.4.1-beta.4")]) {
    let inUse = true;
    const native = goingBack("beta", undefined, { forgetSwitch: async () => { if (inUse) throw new Error("in use"); } });
    await closeTheWindowWhileInstalling(native);
    native.putSwitchBack();
    native.emit({ stage: "latest", operation: "upgrade", nextVersion: "" });
    const app = await native.controller({ version: RUNNING });
    assert.equal(app.getUpdateState().channel, "beta");
    inUse = false;
    await pick(app);
    await new Promise(setImmediate);
    const { page, skipped } = choices(native);
    assert.notDeepEqual({ page, skipped }, { page: "beta", skipped: "0.4.1-beta.3" });
    await native.controller({ version: RUNNING });
    const later = choices(native);
    assert.deepEqual({ page: later.page, skipped: later.skipped }, { page, skipped });
  }
});
