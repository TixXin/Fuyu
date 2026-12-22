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
const saved = (...ids) => JSON.stringify({ version: 1, lastTickAt: NOW, schedules: ids.map(schedule) });

function open(files = {}) {
  const dir = mkdtempSync(join(tmpdir(), "actions-schedule-file-"));
  for (const [name, content] of Object.entries(files)) writeFileSync(join(dir, name), content);
  const timers = [];
  const logs = [];
  const scheduler = createActionScheduler({
    dataDir: dir,
    records: new Map([["local/a", { available: true, disabled: false, revoked: null }]]),
    launch: async () => ({ state: "done" }),
    onChanged: () => {},
    log: (message) => logs.push(message),
    now: () => NOW,
    setTimer: (run, ms) => timers.push({ run, ms }) - 1,
    clearTimer: (index) => delete timers[index],
  });
  cleanup.push(() => scheduler.stop(), () => rmSync(dir, { recursive: true, force: true }));
  return { dir, scheduler, logs, waiting: () => timers.filter(Boolean), read: (name) => readFileSync(join(dir, name), "utf8"), kept: () => readdirSync(dir).filter((name) => name.includes(".bad-")) };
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

test("schedules that cannot be read are left alone, refuse changes, and are read again within a minute", async () => {
  const { dir, scheduler, waiting, kept, logs, read } = open();
  const path = join(dir, "schedules.json");
  mkdirSync(path);
  writeFileSync(join(path, "inside"), "mine");
  await scheduler.start();
  assert.throws(() => scheduler.list(), { code: "schedules-unreadable" });
  await assert.rejects(scheduler.save({ actionId: "local/a", enabled: true, trigger: { kind: "cron", expr: "0 9 * * *" } }), { code: "schedules-unreadable" });
  await assert.rejects(scheduler.remove("sch_1"), { code: "schedules-unreadable" });
  await scheduler.removeByAction("local/a");
  scheduler.resync();
  assert.deepEqual(readdirSync(dir), ["schedules.json"]);
  assert.equal(read(join("schedules.json", "inside")), "mine");
  assert.equal(logs.length, 1);
  assert.deepEqual(waiting().map((timer) => timer.ms), [60_000]);

  renameSync(path, join(dir, "elsewhere"));
  writeFileSync(path, saved("sch_1"));
  waiting()[0].run();
  await new Promise((resolve) => setTimeout(resolve, 100));
  assert.deepEqual(ids(scheduler), ["sch_1"]);
  assert.deepEqual(kept(), []);
});

test("a first start has no schedules and nothing to report", async () => {
  const { scheduler, kept, logs } = open();
  await scheduler.start();
  assert.deepEqual([ids(scheduler), kept(), logs], [[], [], []]);
});
