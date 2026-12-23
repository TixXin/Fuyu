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

function open(files = {}, { gate, onLaunch, dir = mkdtempSync(join(tmpdir(), "actions-schedule-file-")) } = {}) {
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
    launch: async (id) => (launched.push(id), await onLaunch?.(), { state: "done" }),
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
  assert.deepEqual(after, { sch_missed: [false, ["done", true]], sch_now: [false, ["done", false]], sch_skipped: [false, null] });
  assert.equal(scheduler.list().find((item) => item.id === "sch_skipped").offBy, "missed");
});

test("a first start has no schedules and nothing to report", async () => {
  const { scheduler, kept, logs } = open();
  await scheduler.start();
  assert.deepEqual([ids(scheduler), kept(), logs], [[], [], []]);
});

const CRON = { actionId: "local/a", enabled: true, trigger: { kind: "cron", expr: "0 9 * * *" } };
const onDisk = (read) => JSON.parse(read("schedules.json")).schedules;

for (const [how, hurt, extra] of [
  ["deleted", (path) => rmSync(path), []],
  ["damaged", (path) => writeFileSync(path, "{ half"), []],
  ["edited", (path) => writeFileSync(path, saved("sch_1", "sch_2", "sch_new")), ["sch_new"]],
]) test(`schedules are still saved after their file was ${how} while Fuyu runs`, async () => {
  const { dir, scheduler, read } = open({ "schedules.json": saved("sch_1", "sch_2") });
  await scheduler.start();
  await scheduler.remove("sch_2");
  hurt(join(dir, "schedules.json"));
  const first = await scheduler.save(CRON);
  const second = await scheduler.save(CRON);
  const wanted = ["sch_1", ...extra, first.id, second.id].sort();
  assert.deepEqual([ids(scheduler).sort(), onDisk(read).map((item) => item.id).sort()], [wanted, wanted]);
});

for (const stops of [false, true]) test(`a one-time schedule that finished while its file was in use is saved ${stops ? "when the plugin stops" : "within a minute"}`, async () => {
  let path;
  const lock = () => (renameSync(path, `${path}.held`), mkdirSync(path));
  const { dir, scheduler, read, waiting, launched } = open(
    { "schedules.json": file([{ ...schedule("sch_once"), trigger: { kind: "once", runAt: NOW - 60_000 }, catchUpMissed: true }], NOW - 120_000) },
    { onLaunch: () => lock() },
  );
  path = join(dir, "schedules.json");
  await scheduler.start();
  await wait();
  assert.equal(launched.length, 1);
  rmSync(path, { recursive: true });
  renameSync(`${path}.held`, path);
  assert.deepEqual(onDisk(read).map((item) => [item.enabled, item.lastRun]), [[true, null]]);
  if (stops) scheduler.stop();
  else waiting().forEach((timer) => timer.run());
  await wait();
  assert.deepEqual(onDisk(read).map((item) => [item.enabled, item.lastRun?.state]), [[false, "done"]]);
  assert.equal(launched.length, 1);
});

test("an action that ends after its plugin stopped does not undo what the next run saved", async () => {
  let finish;
  const old = open({ "schedules.json": saved("sch_1", "sch_2") }, { onLaunch: () => new Promise((resolve) => (finish = resolve)) });
  await old.scheduler.start();
  const ran = old.scheduler.runNow("sch_1");
  await wait();
  old.scheduler.stop();
  const next = open({}, { dir: old.dir });
  await next.scheduler.start();
  await next.scheduler.remove("sch_2");
  finish();
  await ran;
  assert.deepEqual(onDisk(old.read).map((item) => item.id), ["sch_1"]);
});

const held = (dir) => {
  const path = join(dir, "schedules.json");
  renameSync(path, `${path}.held`);
  mkdirSync(path);
  return () => (rmSync(path, { recursive: true }), renameSync(`${path}.held`, path));
};
const blocked = (dir) => {
  const inTheWay = Array.from({ length: 200 }, (_, at) => join(dir, `schedules.json.${process.pid}.${at + 1}.tmp`));
  inTheWay.forEach((path) => mkdirSync(path));
  return () => inTheWay.forEach((path) => rmSync(path, { recursive: true }));
};
const minuteLater = async (waiting) => (waiting().forEach((timer) => timer.run()), wait());

for (const [why, stopIn, error] of [["is in use", held, { code: "schedules-unreadable" }], ["cannot be replaced", blocked, undefined]]) {
  test(`a new schedule that could not be saved because the file ${why} is not kept, and saving it again makes one`, async () => {
    const { dir, scheduler, read, waiting, launched, clock } = open({ "schedules.json": saved("sch_1") });
    await scheduler.start();
    const release = stopIn(dir);
    await assert.rejects(scheduler.save({ ...CRON, trigger: { kind: "once", runAt: NOW + 30_000 } }), error);
    assert.deepEqual(ids(scheduler), ["sch_1"]);
    release();
    clock.now = NOW + 60_000;
    await minuteLater(waiting);
    assert.deepEqual([onDisk(read).map((item) => item.id), launched], [["sch_1"], []]);
    const again = await scheduler.save(CRON);
    assert.deepEqual([ids(scheduler), onDisk(read).map((item) => item.id)], [["sch_1", again.id], ["sch_1", again.id]]);
  });

  test(`turning off or removing a schedule while its file ${why} fails and leaves it as it was`, async () => {
    const { dir, scheduler, read, waiting } = open({ "schedules.json": saved("sch_1", "sch_2") });
    await scheduler.start();
    const release = stopIn(dir);
    const before = scheduler.list();
    await assert.rejects(scheduler.save({ ...schedule("sch_1"), enabled: false }), error);
    await assert.rejects(scheduler.remove("sch_1"), error);
    assert.deepEqual(scheduler.list(), before);
    release();
    await minuteLater(waiting);
    assert.deepEqual(onDisk(read).map((item) => [item.id, item.enabled]), [["sch_1", true], ["sch_2", true]]);
  });
}

test("a schedule another program added stays when the save that found it fails", async () => {
  const { dir, scheduler, read } = open({ "schedules.json": saved("sch_1") });
  await scheduler.start();
  writeFileSync(join(dir, "schedules.json"), saved("sch_1", "sch_new"));
  const release = blocked(dir);
  await assert.rejects(scheduler.save(CRON));
  assert.deepEqual(ids(scheduler), ["sch_1", "sch_new"]);
  release();
  await scheduler.save({ ...schedule("sch_1"), enabled: false });
  assert.deepEqual(onDisk(read).map((item) => [item.id, item.enabled]), [["sch_1", false], ["sch_new", true]]);
});

test("changes another program made to a known schedule are given up with a line in the log, added ones without", async () => {
  const { dir, scheduler, read, logs } = open({ "schedules.json": saved("sch_1", "sch_2") });
  await scheduler.start();
  const path = join(dir, "schedules.json");
  writeFileSync(path, saved("sch_1", "sch_2", "sch_new"));
  await scheduler.save(CRON);
  assert.deepEqual(logs, []);
  const edited = JSON.parse(read("schedules.json"));
  edited.schedules.find((item) => item.id === "sch_2").enabled = false;
  writeFileSync(path, JSON.stringify(edited));
  await scheduler.save(CRON);
  assert.equal(onDisk(read).find((item) => item.id === "sch_2").enabled, true);
  assert.equal(logs.length, 1);
  assert.match(logs[0], /sch_2/);
  assert.doesNotMatch(logs[0], /sch_1|sch_new/);
});
