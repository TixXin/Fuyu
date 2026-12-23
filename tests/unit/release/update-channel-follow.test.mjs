import assert from "node:assert/strict";
import test from "node:test";
import { CHANNEL_KEY } from "../../../src/desktop/ui/features/updater/storage.ts";
import { ROLLBACK_HOLD_KEY } from "../../../src/desktop/ui/lib/settings-backup/rollbackHold.ts";
import { runtime } from "./updaterTestRuntime.mjs";

const toldChannels = (native) => native.calls.filter((call) => call.command === "updater_keep_channel").map((call) => call.args.channel);

test("a channel picked before the background could follow it reaches the background when a window opens", async () => {
  const native = runtime({ initialStorage: { [CHANNEL_KEY]: "stable" }, channelInFile: "beta" });
  await native.controller({ version: "0.4.1" });
  assert.equal(native.channelInFile(), "stable");
});

test("someone who never picked a channel is not pinned to one", async () => {
  for (const version of ["0.4.1", "0.4.1-beta.2"]) {
    const native = runtime();
    await native.controller({ version });
    assert.deepEqual(toldChannels(native), []);
    assert.equal(native.channelInFile(), null);
  }
});

test("a window opened while going back a version does not pass on the channel of the old backup", async () => {
  const native = runtime({ initialStorage: { [CHANNEL_KEY]: "stable", [ROLLBACK_HOLD_KEY]: "0.4.0" }, channelInFile: "beta" });
  await native.controller({ version: "0.4.1" });
  assert.deepEqual(toldChannels(native), []);
});

test("going back to a stable version without a backup also moves the background to stable, before the install", async () => {
  let whileInstalling;
  const native = runtime({
    initialStorage: { [CHANNEL_KEY]: "beta" },
    channelInFile: "beta",
    rollbackInstall: async () => { whileInstalling = native.channelInFile(); },
  });
  const app = await native.controller({ version: "0.4.1-beta.2" });
  assert.equal(await app.rollbackToVersion("0.4.0", { restoreBackupId: null, switchToStable: true }), true);
  assert.equal(whileInstalling, "stable");
  assert.equal(native.channel(), "stable");
});

test("the background gets its channel back when that install fails", async () => {
  for (const before of ["beta", null]) {
    const native = runtime({
      initialStorage: before === null ? {} : { [CHANNEL_KEY]: before },
      channelInFile: before,
      rollbackInstall: async () => { throw { code: "updater.installFailed", message: "cancelled" }; },
    });
    const app = await native.controller({ version: "0.4.1-beta.2" });
    assert.equal(await app.rollbackToVersion("0.4.0", { restoreBackupId: null, switchToStable: true }), false);
    assert.equal(native.channelInFile(), before);
    assert.equal(native.storage.getItem(CHANNEL_KEY), before);
    assert.equal(app.getUpdateState().commandError?.code, "updater.installFailed");
  }
});

test("staying on the beta channel leaves the background alone", async () => {
  const native = runtime({ initialStorage: { [CHANNEL_KEY]: "beta" }, channelInFile: "beta" });
  const app = await native.controller({ version: "0.4.1-beta.2" });
  assert.equal(await app.rollbackToVersion("0.4.0", { restoreBackupId: null, switchToStable: false }), true);
  assert.equal(native.channelInFile(), "beta");
});

test("going back stops before anything changes when the earlier channel cannot be noted", async () => {
  const native = runtime({
    initialStorage: { [CHANNEL_KEY]: "beta" },
    channelInFile: "beta",
    noteSwitch: async () => { throw new Error("rollback-switched.json: no space"); },
  });
  const app = await native.controller({ version: "0.4.1-beta.2" });
  assert.equal(await app.rollbackToVersion("0.4.0", { restoreBackupId: null, switchToStable: true }), false);
  assert.equal(native.calls.some((call) => call.command === "updater_rollback_install"), false);
  assert.equal(native.storage.getItem(CHANNEL_KEY), "beta");
  assert.equal(native.channelInFile(), "beta");
  assert.notEqual(app.getUpdateState().commandError, null);
});

test("a picked channel is passed on again after the page has made a missing or damaged settings file anew", async () => {
  let damaged = true;
  const native = runtime({
    initialStorage: { [CHANNEL_KEY]: "stable" },
    keepChannel: async () => { if (damaged) throw new Error("settings.json is missing or damaged"); },
  });
  await native.controller({ version: "0.4.1-beta.2" });
  assert.equal(native.channelInFile(), null);
  damaged = false;
  await native.runTimers();
  assert.equal(native.channelInFile(), "stable");
});

test("a settings file that stays damaged is asked for twice, not forever", async () => {
  const native = runtime({ initialStorage: { [CHANNEL_KEY]: "stable" }, keepChannel: async () => { throw new Error("damaged"); } });
  await native.controller({ version: "0.4.1-beta.2" });
  for (let round = 0; round < 3; round += 1) await native.runTimers();
  assert.deepEqual(toldChannels(native), ["stable", "stable"]);
});
