import assert from "node:assert/strict";
import test from "node:test";
import { fingerprint } from "../../../src/desktop/ui/lib/settings-backup/settingsFile.ts";
import { SETTINGS, computer, kernel, read, running, text } from "./settingsClientHarness.mjs";

test("a setting the page had before the file did is sent as found there, a new one as written", async () => {
  const DAILY = "fuyu-daily-widgets";
  const home = kernel({ [SETTINGS]: text({ opacity: 60 }) });
  const store = new Map([[SETTINGS, text({ opacity: 60 })], [DAILY, text({ version: 1, note: "old" })]]);
  const machine = computer(store, home);
  machine.setSynced(fingerprint(home.keys()));
  const window = machine.open();
  await window.client.start();
  assert.deepEqual(home.state.saves.flat().map(({ key, found }) => [key, found]), [[DAILY, true]]);
  window.write("fuyu-locale", "en");
  await window.elapse();
  assert.equal(home.state.saves.at(-1)[0].found, undefined);
});

const DAILY_KEY = "fuyu-daily-widgets";
const POMODORO = { endsAt: 1_800_001_000_000, leftMs: 1_200_000, minutes: 25 };
const IDLE = { endsAt: null, leftMs: 1_500_000, minutes: 25 };
const daily = (value) => ({ version: 1, water: {}, habits: {}, checkins: [], focus: {}, note: "", pomodoro: IDLE, ...value });
const OWN = daily({ water: { "2026-12-20": 6, "2026-12-21": 2 }, habits: { "2026-12-21": [0] }, checkins: ["2026-12-20"], focus: { "2026-12-20": 50 }, note: "mine", pomodoro: POMODORO, waterGoal: 10 });
const THEIRS = daily({ water: { "2026-12-21": 5, "2026-12-22": 1 }, habits: { "2026-12-21": [1] }, checkins: ["2026-12-22"] });
const BOTH = {
  water: { "2026-12-20": 6, "2026-12-21": 5, "2026-12-22": 1 },
  habits: { "2026-12-21": [0, 1] },
  checkins: ["2026-12-20", "2026-12-22"],
  focus: { "2026-12-20": 50 },
  note: "mine",
  pomodoro: POMODORO,
  waterGoal: 10,
};

function assertBoth(actual) {
  for (const [field, expected] of Object.entries(BOTH)) assert.deepEqual(actual[field], expected, field);
}

async function syncedBeforeThePage(write) {
  const before = { [SETTINGS]: text({ opacity: 60 }) };
  const home = kernel(before);
  const store = new Map([...Object.entries(before), [DAILY_KEY, text(OWN)]]);
  const machine = computer(store, home);
  machine.setSynced(fingerprint(before));
  const window = machine.open();
  await home.save([{ key: DAILY_KEY, before: null, after: text(THEIRS) }], false);
  write?.(window);
  await window.client.start();
  await window.elapse();
  return { home, store };
}

test("daily widgets a sync put in the file before the page handed its own over are joined with them", async () => {
  const { home, store } = await syncedBeforeThePage();
  assertBoth(read(store, DAILY_KEY));
  assertBoth(home.setting(DAILY_KEY));
});

test("a click before the page first reads that file drops nothing from either side", async () => {
  const clicked = { ...OWN, water: { ...OWN.water, "2026-12-23": 1 } };
  const { home, store } = await syncedBeforeThePage((window) => window.write(DAILY_KEY, clicked));
  for (const data of [read(store, DAILY_KEY), home.setting(DAILY_KEY)]) {
    assert.deepEqual(data.water, { ...BOTH.water, "2026-12-23": 1 });
    assert.equal(data.note, "mine");
  }
});

test("a sync announced before the page handed its daily widgets over joins them too", async () => {
  const { home, store, windows: [window] } = await running({ [SETTINGS]: text({ opacity: 60 }) });
  store.set(DAILY_KEY, text(OWN));
  await home.save([{ key: DAILY_KEY, before: null, after: text(THEIRS) }], false);
  await window.client.onApplied({ keys: { [DAILY_KEY]: text(THEIRS) }, previous: {} });
  await window.elapse();
  assertBoth(read(store, DAILY_KEY));
  assertBoth(home.setting(DAILY_KEY));
});

test("daily widgets the page already had in the file still take what another device removed", async () => {
  const before = { [SETTINGS]: text({ opacity: 60 }), [DAILY_KEY]: text(OWN) };
  const { home, store, windows: [window] } = await running(before);
  const trimmed = { ...OWN, checkins: [], note: "" };
  await home.save([{ key: DAILY_KEY, before: text(OWN), after: text(trimmed) }], false);
  await window.client.start();
  assert.deepEqual(read(store, DAILY_KEY).checkins, []);
  assert.equal(read(store, DAILY_KEY).note, "");
});

test("a sync for daily widgets updates synced fields and resets while keeping local pomodoro running", async () => {
  const DAILY = "fuyu-daily-widgets";
  const base = { version: 1, water: { "2026-12-25": 4 }, habits: {}, checkins: ["2026-12-25"], focus: {}, note: "", pomodoro: { endsAt: null, leftMs: 1_500_000, minutes: 25 }, waterGoal: 10 };
  const { store, home, machine, windows: [window] } = await running({ [DAILY]: text(base) });
  window.write(DAILY, { ...base, pomodoro: { endsAt: 1_800_001_000_000, leftMs: 1_200_000, minutes: 25 } });
  const synced = { version: 1, water: { "2026-12-25": 4, "2026-12-26": 2 }, habits: {}, checkins: ["2026-12-25", "2026-12-26"], focus: {}, note: "synced note", pomodoro: base.pomodoro, countdowns: [{ name: "Deadline", date: "2027-03-01" }], countdownAt: 0 };
  await home.save([{ key: DAILY, before: text(base), after: text(synced) }], false);
  await window.client.onApplied({ keys: { [DAILY]: text(synced) }, previous: { [DAILY]: text(base) } });
  const applied = read(store, DAILY);
  assert.deepEqual(applied.water, { "2026-12-25": 4, "2026-12-26": 2 });
  assert.deepEqual(applied.checkins, ["2026-12-25", "2026-12-26"]);
  assert.equal(applied.note, "synced note");
  assert.deepEqual(applied.countdowns, [{ name: "Deadline", date: "2027-03-01" }]);
  assert.equal("waterGoal" in applied, false);
  assert.deepEqual(applied.pomodoro, { endsAt: 1_800_001_000_000, leftMs: 1_200_000, minutes: 25 });
  await window.elapse();
  assert.equal(machine.synced(), fingerprint(home.keys()));
});
