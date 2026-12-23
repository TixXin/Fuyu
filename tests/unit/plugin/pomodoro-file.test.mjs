import assert from "node:assert/strict";
import fs, { mkdtempSync, readFileSync, readdirSync, rmSync, writeFileSync } from "node:fs";
import { syncBuiltinESMExports } from "node:module";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { after, before, test } from "node:test";
import { apply } from "../../../plugins/v3/official/pomodoro/src/host.ts";
import { METHODS, todayKey } from "../../../plugins/v3/official/pomodoro/src/model.ts";
import { normalizeStored } from "../../../plugins/v3/official/pomodoro/src/model.ts";
import { mergeBack } from "../../../plugins/v3/official/pomodoro/src/storage.ts";
import { runOfficialHost, settled } from "./officialHostHarness.mjs";

const scratch = mkdtempSync(join(tmpdir(), "fuyu-pomodoro-file-"));
const warn = console.warn;
before(() => {
  console.warn = () => {};
});
after(() => {
  console.warn = warn;
  rmSync(scratch, { recursive: true, force: true });
});

const saved = (extra = {}) => `${JSON.stringify({ focusMinutes: 50, dailyGoal: 6, date: todayKey(), rounds: 3, streak: 3, ...extra })}\n`;

function start(t, dataDir, timers = []) {
  const items = new Map(timers.map((timer) => [timer.id, timer]));
  const removed = [];
  let seq = 0;
  const list = () => ({ timers: [...items.values()], at: Date.now() });
  const services = {
    "timers/v1": {
      list: async () => list(),
      start: async ({ durationMs }) => {
        const timer = { id: `new-${(seq += 1)}`, kind: "countdown", durationMs, elapsedMs: 0, runningSince: Date.now(), alerted: false, hidden: true, owner: "@fuyu/pomodoro" };
        items.set(timer.id, timer);
        return { timer };
      },
      remove: async ({ id }) => {
        removed.push(id);
        return { removed: items.delete(id) };
      },
    },
    "todos/v1": { list: async () => ({ todos: [] }), update: async () => ({}) },
    "messages/v1": { notify: async () => ({}) },
  };
  const host = runOfficialHost(t, apply, { dataDir, services });
  return { ...host, removed, due: (id) => host.emit("timers/v1", "due", { timer: items.get(id) }) };
}

function holdFile(t) {
  const real = fs.readFileSync;
  const release = () => {
    fs.readFileSync = real;
    syncBuiltinESMExports();
  };
  fs.readFileSync = (path, ...rest) => {
    if (String(path).endsWith("pomodoro.json")) throw Object.assign(new Error("held"), { code: "EBUSY" });
    return real(path, ...rest);
  };
  syncBuiltinESMExports();
  t.after(release);
  return release;
}

function place(content) {
  const dataDir = mkdtempSync(join(scratch, "case-"));
  writeFileSync(join(dataDir, "pomodoro.json"), content);
  return dataDir;
}

const onDisk = (dataDir) => JSON.parse(readFileSync(join(dataDir, "pomodoro.json"), "utf8"));

test("a damaged pomodoro file is kept aside, and the settings and rounds come back from the backup", async (t) => {
  const dataDir = place(saved());
  await start(t, dataDir).call(METHODS.snapshot);
  writeFileSync(join(dataDir, "pomodoro.json"), '{ "focusMinutes": 5');
  const state = await start(t, dataDir).call(METHODS.snapshot);
  assert.deepEqual([state.settings.focusMinutes, state.settings.dailyGoal, state.rounds], [50, 6, 3]);
  assert.equal(onDisk(dataDir).focusMinutes, 50);
  assert.equal(readdirSync(dataDir).filter((name) => name.includes(".bad-")).length, 1);
});

test("a file that can't be read for a moment is not overwritten, and the rounds finished meanwhile are added", async (t) => {
  const content = saved();
  const dataDir = place(content);
  const release = holdFile(t);
  const host = start(t, dataDir);
  await settled();
  await assert.rejects(host.call(METHODS.setSettings, { sound: true }), { code: "file-unreadable" });
  await host.call(METHODS.start);
  host.due("new-1");
  await settled(60);
  assert.equal((await host.call(METHODS.snapshot)).rounds, 1);
  release();
  assert.equal(readFileSync(join(dataDir, "pomodoro.json"), "utf8"), content);
  await host.advance(16_000);
  const state = await host.call(METHODS.snapshot);
  assert.deepEqual([state.rounds, state.settings.focusMinutes, state.settings.dailyGoal], [4, 50, 6]);
  assert.deepEqual([onDisk(dataDir).rounds, onDisk(dataDir).focusMinutes], [4, 50]);
});

test("a running round is not removed while the file can't be read", async (t) => {
  const running = { id: "run", kind: "countdown", durationMs: 3_000_000, elapsedMs: 0, runningSince: Date.now(), alerted: false, hidden: true, owner: "@fuyu/pomodoro" };
  const dataDir = place(saved({ phase: "focus", activeTimerId: "run", activeLabel: "Report", plannedMs: 3_000_000 }));
  const release = holdFile(t);
  const host = start(t, dataDir, [running]);
  await settled();
  assert.deepEqual(host.removed, []);
  release();
  await host.advance(16_000);
  const state = await host.call(METHODS.snapshot);
  assert.deepEqual([state.phase, state.activeLabel, state.timer?.id, state.rounds], ["focus", "Report", "run", 3]);
});

test("a long break taken while the file couldn't be read is not offered again", () => {
  const state = (extra) => normalizeStored({ date: todayKey(), roundsBeforeLong: 4, ...extra });
  const old = state({ rounds: 3, streak: 3 });
  const after = (now, before = old, loaded = old) => {
    const { rounds, streak, breakDue } = mergeBack(before, state(now), loaded);
    return [rounds, streak, breakDue];
  };
  assert.deepEqual(after({ rounds: 4, streak: 0 }), [4, 0, null]);
  assert.deepEqual(after({ rounds: 5, streak: 1, breakDue: "short" }), [5, 1, "short"]);
  assert.deepEqual(after({ rounds: 4, streak: 4, breakDue: "long" }), [4, 4, "long"]);
  assert.deepEqual(after({ rounds: 3, streak: 3 }), [3, 3, null]);
  const due = state({ rounds: 4, streak: 4, breakDue: "long" });
  assert.deepEqual(after({ rounds: 4, streak: 0 }, due, due), [4, 0, null]);
  assert.deepEqual(after({ rounds: 1, streak: 1, breakDue: "short" }, state({})), [4, 4, "short"]);
});
