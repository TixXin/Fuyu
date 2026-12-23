import assert from "node:assert/strict";
import { mkdirSync, mkdtempSync, readFileSync, readdirSync, renameSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { after, afterEach, test } from "node:test";
import { fileURLToPath } from "node:url";
import { startHost } from "@fuyu/plugin-base/host";
import { createTimerClock } from "../../../src/desktop/ui/features/timer/host/clock.mjs";
import { isFinished, newCountdown, newStopwatch, elapsedOf, paused, remainingOf } from "../../../src/desktop/ui/features/timer/timers.ts";

const BUILTINS = fileURLToPath(new URL("../../../src/desktop/ui/features/", import.meta.url));
const MINUTE = 60_000;
const HOUR = 60 * MINUTE;
const START = Date.UTC(2026, 11, 21, 8);

const realNow = Date.now;
const cleanup = [];
afterEach(() => {
  Date.now = realNow;
});
after(async () => {
  for (const step of cleanup.reverse()) await step();
});

function clocks() {
  const at = { wall: START, steady: 5000 };
  const clock = createTimerClock({ wall: () => at.wall, steady: () => at.steady });
  return { clock, pass: (wall, steady = wall) => void ((at.wall += wall), (at.steady += steady)) };
}

test("a clock set back does not make a countdown late, and setting it right again does not make it early", () => {
  const { clock, pass } = clocks();
  let { timers } = clock.settle([newCountdown("a", 10 * MINUTE, START)]);
  pass(4 * MINUTE - HOUR, 4 * MINUTE);
  let step = clock.settle(timers);
  assert.equal(remainingOf(step.timers[0], step.now), 6 * MINUTE);
  timers = step.timers;
  pass(MINUTE + HOUR, MINUTE);
  step = clock.settle(timers);
  assert.equal(remainingOf(step.timers[0], step.now), 5 * MINUTE);
  timers = step.timers;
  pass(5 * MINUTE - HOUR, 5 * MINUTE);
  step = clock.settle(timers);
  assert.ok(isFinished(step.timers[0], step.now));
});

test("time asleep counts even when the steady clock stood still", () => {
  const { clock, pass } = clocks();
  const { timers } = clock.settle([newCountdown("a", 10 * MINUTE, START)]);
  pass(8 * HOUR, 1000);
  const step = clock.settle(timers);
  assert.ok(isFinished(step.timers[0], step.now));
});

test("small differences between the clocks change nothing, and a stopwatch keeps its time too", () => {
  const { clock, pass } = clocks();
  const { timers } = clock.settle([newCountdown("a", 10 * MINUTE, START), newStopwatch("b", START)]);
  pass(MINUTE - 1000, MINUTE);
  assert.equal(clock.settle(timers).timers, timers);
  pass(-HOUR, 0);
  const step = clock.settle(timers);
  assert.equal(elapsedOf(step.timers[1], step.now), MINUTE);
});

test("after a restart only the wall clock counts, and a start in the future counts from now", () => {
  const { clock, pass } = clocks();
  const { timers } = clock.settle([newCountdown("past", 10 * MINUTE, START - 4 * MINUTE), newCountdown("future", 10 * MINUTE, START + HOUR)]);
  assert.deepEqual(timers.map((timer) => remainingOf(timer, START)), [6 * MINUTE, 10 * MINUTE]);
  pass(10 * MINUTE);
  const step = clock.settle(timers);
  assert.ok(step.timers.every((timer) => isFinished(timer, step.now)));
});

test("time asleep counts for a countdown whose saved start was in the future", () => {
  const { clock, pass } = clocks();
  let { timers } = clock.settle([newCountdown("future", 10 * MINUTE, START + HOUR)]);
  assert.equal(timers[0].runningSince, START);
  pass(4 * MINUTE);
  timers = clock.settle(timers).timers;
  pass(10 * MINUTE, 0);
  const step = clock.settle(timers);
  assert.ok(isFinished(step.timers[0], step.now));
});

test("a pause is not counted when the timer runs again", () => {
  const { clock, pass } = clocks();
  const { timers } = clock.settle([newCountdown("a", 10 * MINUTE, START)]);
  pass(MINUTE);
  const held = [paused(timers[0], START + MINUTE)];
  clock.settle(held);
  pass(HOUR);
  const step = clock.settle([{ ...held[0], runningSince: START + MINUTE + HOUR }]);
  assert.equal(remainingOf(step.timers[0], step.now), 9 * MINUTE);
});

const sleep = (ms) => new Promise((resolve) => setTimeout(resolve, ms));

async function until(check, ms = 4000) {
  for (let waited = 0; waited < ms && !check(); waited += 10) await sleep(10);
  return check();
}

function space(files = {}) {
  const dir = mkdtempSync(join(tmpdir(), "timer-clock-"));
  cleanup.push(() => rmSync(dir, { recursive: true, force: true }));
  writeFileSync(join(dir, "plugins.yml"), "[]\n");
  const data = join(dir, "data", "timer");
  mkdirSync(data, { recursive: true });
  for (const [name, text] of Object.entries(files)) writeFileSync(join(data, name), text);
  const kept = () => readdirSync(data).filter((name) => name.startsWith("timers.json.bad-"));
  return { dir, data, kept, read: (name = "timers.json") => readFileSync(join(data, name), "utf8") };
}

async function open(dir) {
  const host = await startHost({ dir, builtins: BUILTINS });
  let stopping = null;
  const stop = () => (stopping ??= host.stop());
  cleanup.push(stop);
  await host.settle();
  const due = [];
  const changed = [];
  const publish = (_name, { event, data }) => void (event === "due" ? due.push(data.timer.id) : event === "changed" && changed.push(data.timers));
  host.serviceHub.attachWindows({ connected: () => ["main"], publish });
  host.serviceHub.windowCall("service.on", { service: "timers/v1", event: "changed" }, "main");
  host.serviceHub.windowCall("service.on", { service: "timers/v1", event: "due" }, "main");
  const waiting = () => host.status().find((plugin) => plugin.id === "timer").usage.timers;
  return { stop, due, changed, waiting, call: (method, params) => host.serviceHub.windowCall("service.call", { service: "timers/v1", method, params }, "main") };
}

function watchMinutely(t) {
  const real = globalThis.setTimeout;
  const minutely = [];
  const handles = new Set();
  globalThis.setTimeout = (run, ms, ...args) => {
    if (ms !== MINUTE) return real(run, ms, ...args);
    const handle = real(run, ms, ...args);
    handles.add(handle);
    minutely.push(() => {
      handles.delete(handle);
      clearTimeout(handle);
      run();
    });
    return handle;
  };
  t.after(() => {
    globalThis.setTimeout = real;
    for (const handle of handles) clearTimeout(handle);
  });
  return minutely;
}

const saved = (id) => `${JSON.stringify({ version: 1, timers: [newCountdown(id, HOUR, realNow())] })}\n`;
const ids = async (host) => (await host.call("list", null)).timers.map((timer) => timer.id);

test("a running countdown rings on time once when the system clock is set back an hour", async () => {
  const host = await open(space().dir);
  const { timer } = await host.call("start", { kind: "countdown", durationMs: 1000 });
  Date.now = () => realNow() - HOUR;
  assert.ok(await until(() => host.due.length > 0), "the countdown waited for the clock to catch up");
  await sleep(300);
  assert.deepEqual(host.due, [timer.id]);
});

test("a start in the future is put right in the file at once", async () => {
  const ahead = realNow() + HOUR;
  const place = space({ "timers.json": JSON.stringify({ version: 1, timers: [newStopwatch("ahead", ahead)] }) });
  await open(place.dir);
  const { runningSince } = JSON.parse(place.read()).timers[0];
  assert.ok(runningSince <= realNow() && runningSince > realNow() - MINUTE, `${runningSince}`);
});

test("a stopwatch running alone notices within a minute that the clock was set back", async (t) => {
  const minutely = watchMinutely(t);
  const place = space();
  const host = await open(place.dir);
  minutely.length = 0;
  const { timer } = await host.call("start", { kind: "stopwatch" });
  assert.equal(host.waiting(), 1);
  Date.now = () => realNow() - HOUR;
  minutely.splice(0).forEach((run) => run());
  const saved = JSON.parse(place.read()).timers[0].runningSince;
  assert.ok(Math.abs(timer.runningSince - HOUR - saved) < 5000, `${timer.runningSince} -> ${saved}`);
  assert.deepEqual(host.changed.at(-1)?.map((entry) => entry.runningSince), [saved]);
  assert.ok(minutely.length > 0, "it does not look again");
  assert.equal(host.waiting(), 1);
  minutely.length = 0;
  await host.call("pause", { id: timer.id });
  assert.equal(minutely.length, 0);
  assert.equal(host.waiting(), 0);
});

test("a damaged file is kept and the last good copy carries on", async () => {
  const place = space({ "timers.json": '{"version":1,"tim', "timers.json.bak": saved("good") });
  const host = await open(place.dir);
  assert.deepEqual(await ids(host), ["good"]);
  assert.equal(place.kept().length, 1);
  assert.equal(place.read(place.kept()[0]), '{"version":1,"tim');
  await host.call("start", { kind: "stopwatch" });
  assert.equal(JSON.parse(place.read()).timers.length, 2);
  assert.equal(place.read("timers.json.bak"), place.read());
});

test("a damaged file without a copy is kept before anything is saved over it", async () => {
  for (const text of ["\0\0\0\0", "null", '{"version":1}']) {
    const place = space({ "timers.json": text });
    const host = await open(place.dir);
    assert.deepEqual(await ids(host), []);
    await host.call("start", { kind: "stopwatch" });
    assert.deepEqual(place.kept().map((name) => place.read(name)), [text]);
    assert.equal(JSON.parse(place.read()).timers.length, 1);
    await host.stop();
  }
});

test("a good file is read as before and leaves nothing behind", async () => {
  const place = space({ "timers.json": saved("mine"), "timers.json.bak": saved("older") });
  const host = await open(place.dir);
  assert.deepEqual(await ids(host), ["mine"]);
  assert.deepEqual(place.kept(), []);
});

for (const copy of [false, true]) test(`timers that cannot be read are not replaced, and join the new ones within a minute${copy ? ", also with a copy" : ""}`, async (t) => {
  const minutely = watchMinutely(t);
  const timers = (...names) => `${JSON.stringify({ version: 1, timers: names.map((name) => newCountdown(name, HOUR, realNow())) })}\n`;
  const place = space(copy ? { "timers.json.bak": timers("seen") } : {});
  const file = join(place.data, "timers.json");
  mkdirSync(file);
  const host = await open(place.dir);
  assert.deepEqual(await ids(host), copy ? ["seen"] : []);
  const { timer } = await host.call("start", { kind: "stopwatch" });
  if (copy) await host.call("remove", { id: "seen" });
  assert.deepEqual([place.kept(), readdirSync(file)], [[], []]);

  renameSync(file, join(place.data, "elsewhere"));
  writeFileSync(file, copy ? timers("seen", "missed") : timers("missed"));
  minutely.splice(0).forEach((run) => run());
  assert.deepEqual(host.changed.at(-1).map((entry) => entry.id), [timer.id, "missed"]);
  assert.deepEqual(JSON.parse(place.read()).timers.map((entry) => entry.id), [timer.id, "missed"]);
  assert.deepEqual(place.kept(), []);
});

function minutely(t) {
  const real = globalThis.setTimeout;
  const runs = [];
  globalThis.setTimeout = (run, ms, ...args) => (ms === MINUTE && runs.push(run), real(run, ms, ...args));
  t.after(() => {
    globalThis.setTimeout = real;
  });
  return () => runs.splice(0).forEach((run) => run());
}

const onDisk = (place) => JSON.parse(place.read()).timers.map((entry) => entry.id);

test("a timer removed while its file is in use does not come back", async (t) => {
  const aMinuteLater = minutely(t);
  const rung = { ...newCountdown("rung", HOUR, realNow()), elapsedMs: HOUR, runningSince: null, alerted: true };
  const place = space({ "timers.json": JSON.stringify({ version: 1, timers: [newCountdown("stays", HOUR, realNow()), rung] }) });
  const file = join(place.data, "timers.json");
  const host = await open(place.dir);
  renameSync(file, `${file}.held`);
  mkdirSync(file);
  await host.call("remove", { id: "rung" });
  rmSync(file, { recursive: true });
  renameSync(`${file}.held`, file);
  assert.deepEqual(await ids(host), ["stays"]);
  aMinuteLater();
  assert.deepEqual([await ids(host), onDisk(place)], [["stays"], ["stays"]]);
});

for (const stops of [false, true]) test(`a change that could not replace the file is saved ${stops ? "when the plugin stops" : "within a minute"}`, async (t) => {
  const aMinuteLater = minutely(t);
  const place = space({ "timers.json": saved("mine") });
  const host = await open(place.dir);
  const inTheWay = Array.from({ length: 200 }, (_, index) => join(place.data, `timers.json.${process.pid}.${index + 1}.tmp`));
  inTheWay.forEach((path) => mkdirSync(path));
  await host.call("remove", { id: "mine" });
  assert.deepEqual(onDisk(place), ["mine"]);
  inTheWay.forEach((path) => rmSync(path, { recursive: true }));
  if (stops) await host.stop();
  else aMinuteLater();
  assert.deepEqual(onDisk(place), []);
});
