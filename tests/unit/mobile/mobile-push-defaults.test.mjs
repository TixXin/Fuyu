import assert from "node:assert/strict";
import { test } from "node:test";
import "./phoneRuntime.mjs";

const { readPrefs, createPrefsStore, PUSH_DEFAULTS_VERSION } = await import("../../../src/mobile/src/push/prefs.ts");
const { notificationsActive } = await import("../../../src/mobile/src/push/notifyState.ts");

function memoryIo(initial) {
  const state = { stored: initial, writes: [] };
  return {
    state,
    io: {
      read: async () => state.stored,
      write: async (value) => {
        state.writes.push(value);
        state.stored = JSON.parse(JSON.stringify(value));
      },
    },
  };
}

test("a fresh install starts with alerts and keep-connected on", async () => {
  for (const empty of [null, undefined, "junk"]) {
    const prefs = readPrefs(empty);
    assert.equal(prefs.enabled, true);
    assert.equal(prefs.keepAlive, true);
    assert.equal(prefs.version, PUSH_DEFAULTS_VERSION);
  }
});

test("old data with an explicit off stays off", () => {
  const prefs = readPrefs({ enabled: false, keepAlive: false, promptDismissed: true });
  assert.equal(prefs.enabled, false);
  assert.equal(prefs.keepAlive, false);
  assert.equal(prefs.promptDismissed, true);
});

test("old data that lacks the fields keeps the old reading, off", () => {
  for (const legacy of [{}, { sawApproval: true }, { kinds: {} }]) {
    const prefs = readPrefs(legacy);
    assert.equal(prefs.enabled, false);
    assert.equal(prefs.keepAlive, false);
  }
});

test("old data that was on stays on", () => {
  const prefs = readPrefs({ enabled: true, keepAlive: true });
  assert.equal(prefs.enabled, true);
  assert.equal(prefs.keepAlive, true);
});

test("data with the new version reads the stored switches as they are", () => {
  const off = readPrefs({ version: PUSH_DEFAULTS_VERSION, enabled: false, keepAlive: false });
  assert.equal(off.enabled, false);
  assert.equal(off.keepAlive, false);
  const missing = readPrefs({ version: PUSH_DEFAULTS_VERSION });
  assert.equal(missing.enabled, true);
  assert.equal(missing.keepAlive, true);
});

test("the version is added once on first read and only then", async () => {
  const legacy = memoryIo({ enabled: false, keepAlive: false });
  const first = createPrefsStore(legacy.io);
  await first.load();
  assert.equal(legacy.state.writes.length, 1);
  assert.equal(legacy.state.writes[0].version, PUSH_DEFAULTS_VERSION);
  assert.equal(legacy.state.writes[0].enabled, false);
  const second = createPrefsStore(legacy.io);
  await second.load();
  assert.equal(legacy.state.writes.length, 1);
  assert.equal(second.get().enabled, false);
});

test("a fresh install records its defaults once and a later off choice survives a restart", async () => {
  const fresh = memoryIo(null);
  const first = createPrefsStore(fresh.io);
  await first.load();
  assert.equal(first.get().enabled, true);
  assert.equal(fresh.state.writes.length, 1);
  await first.update({ enabled: false, keepAlive: false });
  const restarted = createPrefsStore(fresh.io);
  await restarted.load();
  assert.equal(restarted.get().enabled, false);
  assert.equal(restarted.get().keepAlive, false);
});

test("alerts count as on only when the system permission is granted and the user has been asked", () => {
  assert.equal(notificationsActive({ enabled: true, asked: true }, "granted"), true);
  assert.equal(notificationsActive({ enabled: true, asked: true }, "undetermined"), false);
  assert.equal(notificationsActive({ enabled: true, asked: true }, "denied"), false);
  assert.equal(notificationsActive({ enabled: false, asked: true }, "granted"), false);
  assert.equal(notificationsActive({ enabled: true, asked: false }, "granted"), false);
});

test("a fresh install has not been asked yet, old data counts as already asked", () => {
  assert.equal(readPrefs(null).asked, false);
  assert.equal(readPrefs({ enabled: true }).asked, true);
  assert.equal(readPrefs({ enabled: false }).asked, true);
  assert.equal(readPrefs({ version: PUSH_DEFAULTS_VERSION, enabled: true }).asked, false);
  assert.equal(readPrefs({ version: PUSH_DEFAULTS_VERSION, enabled: true, asked: true }).asked, true);
});
