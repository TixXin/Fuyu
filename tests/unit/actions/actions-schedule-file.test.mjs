import assert from "node:assert/strict";
import { mkdirSync, mkdtempSync, readFileSync, readdirSync, renameSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { after, test } from "node:test";
import { createActionScheduler } from "../../../src/desktop/ui/features/actions/host/scheduler.mjs";

const cleanup = [];
after(() => cleanup.forEach((step) => step()));

const NOW = Date.UTC(2026, 11, 22, 12);
const schedule = (id) => ({ id, actionId: "local/a", enabled: true, trigger: { kind: "cron", expr: "0 9 * * *" }, catchUpMissed: false, notifyOnFailure: true, createdAt: 1, updatedAt: 1, lastRun: null });
const file = (schedules, lastTickAt = NOW) => JSON.stringify({ version: 1, lastTickAt, schedules });
const saved = (...ids) => file(ids.map(schedule));
const wait = () => new Promise((resolve) => setTimeout(resolve, 100));

function open(files = {}, { gate } = {}) {
  const dir = mkdtempSync(join(tmpdir(), "actions-schedule-file-"));
  for (const [name, content] of Object.entries(files)) writeFileSync(join(dir, name), content);
  const timers = [];
  const logs = [];
  const changes = [];
  const launched = [];
  const clock = { now: NOW };
  const scheduler = createActionScheduler({
    dataDir: dir,
    records: new Map([["local/a", { available: true, disabled: false, revoked: null }]]),
    ...(gate ? { gate } : {}),
    launch: async (id) => (launched.push(id), { state: "done" }),
    onChanged: (ids) => changes.push(ids),
    log: (message) => logs.push(message),
    now: () => clock.now,
    setTimer: (run, ms) => timers.push({ run, ms }) - 1,
    clearTimer: (index) => delete timers[index],
  });
  cleanup.push(() => scheduler.stop(), () => rmSync(dir, { recursive: true, force: true }));
  return { dir, scheduler, logs, changes, launched, clock, waiting: () => timers.filter(Boolean), read: (name) => readFileSync(join(dir, name), "utf8"), kept: () => readdirSync(dir).filter((name) => name.includes(".bad-")) };
}

const ids = (scheduler) => scheduler.list().map((item) => item.id);

test("damaged schedules come back from the last good copy and the damaged file is kept", async () => {
  const { scheduler, read, kept, logs } = open({ "schedules.json": '{"version":1,"sch', "schedules.json.bak": saved("sch_1", "sch_2") });
  await scheduler.start();
  assert.deepEqual(ids(scheduler), ["sch_1", "sch_2"]);
  assert.deepEqual(kept().map(read), ['{"version":1,"sch']);
  assert.equal(JSON.parse(read("schedules.json")).schedules.length, 2);
  assert.equal(logs.length, 1);
});

test("damaged schedules without a copy are kept before the empty list is saved", async () => {
  const { scheduler, read, kept } = open({ "schedules.json": '{"version":1}' });
  await scheduler.start();
  assert.deepEqual(ids(scheduler), []);
  assert.deepEqual(kept().map(read), ['{"version":1}']);
});

for (const copy of [null, saved("sch_old")]) test(`schedules that cannot be read are left alone, refuse changes, and are read again within a minute${copy ? ", also with a copy" : ""}`, async () => {
  const { dir, scheduler, waiting, kept, logs, read, changes } = open(copy ? { "schedules.json.bak": copy } : {});
  const path = join(dir, "schedules.json");
  mkdirSync(path);
  writeFileSync(join(path, "inside"), "mine");
  await scheduler.start();
  assert.throws(() => scheduler.list(), { code: "schedules-unreadable" });
  await assert.rejects(scheduler.save({ actionId: "local/a", enabled: true, trigger: { kind: "cron", expr: "0 9 * * *" } }), { code: "schedules-unreadable" });
  await assert.rejects(scheduler.remove("sch_1"), { code: "schedules-unreadable" });
  await scheduler.removeByAction("local/a");
  scheduler.resync();
  assert.deepEqual(readdirSync(dir), copy ? ["schedules.json", "schedules.json.bak"] : ["schedules.json"]);
  if (copy) assert.equal(read("schedules.json.bak"), copy);
  assert.equal(read(join("schedules.json", "inside")), "mine");
  assert.equal(logs.length, 1);
  assert.deepEqual(waiting().map((timer) => timer.ms), [60_000]);

  renameSync(path, join(dir, "elsewhere"));
  writeFileSync(path, saved("sch_1"));
  assert.deepEqual(changes, []);
  waiting()[0].run();
  await wait();
  assert.deepEqual(ids(scheduler), ["sch_1"]);
  assert.deepEqual(changes, [["local/a"]]);
  assert.deepEqual(kept(), []);
});

test("nothing is started or written while the choices about actions cannot be read, and what came due then runs after", async () => {
  const MINUTE = 60_000;
  const once = (id, at, catchUpMissed) => ({ ...schedule(id), trigger: { kind: "once", runAt: at }, catchUpMissed });
  const before = file([once("sch_missed", NOW - 5 * MINUTE, true), once("sch_skipped", NOW - 5 * MINUTE, false), once("sch_now", NOW + 30_000, false)], NOW - 10 * MINUTE);
  const problem = Object.assign(new Error("not now"), { code: "state-unreadable" });
  let held = true;
  const { scheduler, read, waiting, launched, clock, changes } = open({ "schedules.json": before }, { gate: async () => { if (held) throw problem; } });
  await scheduler.start();
  assert.throws(() => scheduler.list(), problem);
  await assert.rejects(scheduler.runNow("sch_now"), problem);
  await scheduler.tick();
  assert.equal(read("schedules.json"), before);
  assert.deepEqual([launched, changes], [[], []]);

  held = false;
  clock.now = NOW + MINUTE;
  waiting()[0].run();
  await wait();
  assert.equal(launched.length, 2);
  const after = Object.fromEntries(scheduler.list().map((item) => [item.id, [item.enabled, item.lastRun && [item.lastRun.state, item.lastRun.catchUp]]]));
  assert.deepEqual(after, { sch_missed: [false, ["done", true]], sch_now: [false, ["done", false]], sch_skipped: [true, null] });
});

test("a first start has no schedules and nothing to report", async () => {
  const { scheduler, kept, logs } = open();
  await scheduler.start();
  assert.deepEqual([ids(scheduler), kept(), logs], [[], [], []]);
});
