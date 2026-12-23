import assert from "node:assert/strict";
import { mkdirSync, mkdtempSync, readFileSync, renameSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { createInterface } from "node:readline";
import { PassThrough } from "node:stream";
import { after, test } from "node:test";
import { fileURLToPath } from "node:url";
import { startHost } from "@fuyu/plugin-base/host";
import { connect } from "../../../packages/plugin-base/src/host/rpc.mjs";

const BUILTINS = fileURLToPath(new URL("../../../src/desktop/ui/features/", import.meta.url));

const cleanup = [];
after(async () => {
  for (const step of cleanup.reverse()) await step();
});

async function until(check, ms = 5000) {
  const deadline = Date.now() + ms;
  while (Date.now() < deadline && !check()) await new Promise((resolve) => setTimeout(resolve, 10));
  return check();
}

async function open(saved, { failures = 0, code = -32000, silent = false, records = () => [], silentStandby = false, answerAfter = 0 } = {}) {
  const dir = mkdtempSync(join(tmpdir(), "timer-ringing-"));
  cleanup.push(() => rmSync(dir, { recursive: true, force: true }));
  writeFileSync(join(dir, "plugins.yml"), "[]\n");
  if (saved) {
    mkdirSync(join(dir, "data", "timer"), { recursive: true });
    writeFileSync(join(dir, "data", "timer", "timers.json"), JSON.stringify(saved));
  }
  const toHost = new PassThrough();
  const fromHost = new PassThrough();
  const told = [];
  const standby = [];
  let left = failures;
  const write = (message) => toHost.write(`${JSON.stringify({ jsonrpc: "2.0", ...message })}\n`);
  createInterface({ input: fromHost }).on("line", (line) => {
    const { id, method, params } = JSON.parse(line);
    if (method === "timers.ringing") told.push(params);
    if (method === "timers.standby") {
      if (silentStandby) return;
      standby.push(params);
      const result = records(params);
      if (answerAfter > 0 && standby.length === 1) setTimeout(() => write({ id, result }), answerAfter);
      else write({ id, result });
      return;
    }
    if (id === undefined || (silent && method === "timers.ringing")) return;
    if (method === "timers.ringing" && left > 0) {
      left -= 1;
      write({ id, error: { code, message: "the kernel is busy" } });
    } else write({ id, result: null });
  });
  const logged = [];
  const host = await startHost({ dir, builtins: BUILTINS, onLog: (entry) => logged.push(JSON.stringify(entry)), rpc: connect({ input: toHost, write: (text) => fromHost.write(text) }) });
  cleanup.push(() => host.stop());
  await host.settle();
  const call = (method, params) => host.serviceHub.windowCall("service.call", { service: "timers/v1", method, params }, "main");
  const waiting = () => host.status().find((plugin) => plugin.id === "timer").usage.timers;
  return { told, standby, dir, call, waiting, host, warned: () => logged, act: (id, action) => write({ method: "event", params: { name: "timers.acted", data: { id, action } } }) };
}

test("the kernel hears a countdown ring once, and when it stops ringing", async () => {
  const { told, call } = await open();
  const { timer } = await call("start", { kind: "countdown", durationMs: 1000 });
  assert.ok(await until(() => told.length > 0));
  assert.deepEqual(told, [{ timers: [{ id: timer.id, durationMs: 1000 }], fresh: true }]);
  await call("start", { kind: "stopwatch" });
  assert.equal(told.length, 1);
  await call("dismissRinging", null);
  assert.ok(await until(() => told.length > 1));
  assert.deepEqual(told[1], { timers: [], fresh: false });
});

test("a system notification can add five minutes or close the timer without a page", async () => {
  const { told, call, act } = await open();
  const { timer } = await call("start", { kind: "countdown", durationMs: 1000 });
  assert.ok(await until(() => told.length === 1));
  act(timer.id, "snooze");
  assert.ok(await until(() => told.length === 2));
  const [extended] = (await call("list", null)).timers;
  assert.deepEqual([extended.id, extended.alerted], [timer.id, false]);
  act(timer.id, "dismiss");
  await new Promise((resolve) => setTimeout(resolve, 50));
  assert.equal((await call("list", null)).timers.length, 1);
});

test("a countdown that ran out while Fuyu was closed is shown without a sound", async () => {
  const { told } = await open({
    version: 1,
    timers: [{ id: "old", kind: "countdown", durationMs: 60_000, elapsedMs: 0, runningSince: Date.now() - 3_600_000, alerted: false }],
  });
  assert.ok(await until(() => told.length > 0));
  assert.deepEqual(told.map(({ timers, fresh }) => [timers.map(({ id }) => id), fresh]), [[["old"], false]]);
});

test("a ring the kernel did not take is told again until it does, then no more", async () => {
  const { told, call, waiting } = await open(undefined, { failures: 1 });
  const { timer } = await call("start", { kind: "countdown", durationMs: 1000 });
  assert.ok(await until(() => told.length === 2), "the ring was not told again");
  const ring = { timers: [{ id: timer.id, durationMs: 1000 }], fresh: true };
  assert.deepEqual(told, [ring, ring]);
  assert.ok(await until(() => waiting() === 0));
  await new Promise((resolve) => setTimeout(resolve, 1500));
  assert.equal(told.length, 2);
});

test("a ring closed before it is told again is not brought back", async () => {
  const { told, call, waiting } = await open(undefined, { failures: 1 });
  await call("start", { kind: "countdown", durationMs: 1000 });
  assert.ok(await until(() => told.length === 1 && waiting() === 1));
  await call("dismissRinging", null);
  assert.ok(await until(() => told.length === 2));
  assert.deepEqual(told[1], { timers: [], fresh: false });
  assert.equal(waiting(), 0);
});

test("a kernel that does not know the call is not asked over and over", async () => {
  const { told, call, waiting } = await open(undefined, { failures: 1, code: "no-method" });
  await call("start", { kind: "countdown", durationMs: 1000 });
  assert.ok(await until(() => told.length === 1));
  await new Promise((resolve) => setTimeout(resolve, 100));
  assert.equal(waiting(), 0);
});

test("a call cut off because the timer stopped is not reported as a failure to try again", async () => {
  const { told, call, host, warned } = await open(undefined, { silent: true });
  await call("start", { kind: "countdown", durationMs: 1000 });
  assert.ok(await until(() => told.length === 1));
  const timerPlugin = [...host.ctx.loader.entries()].find((entry) => entry.options.id === "timer");
  assert.ok(timerPlugin);
  await timerPlugin.dispose();
  await new Promise((resolve) => setImmediate(resolve));
  assert.deepEqual(warned().filter((line) => line.includes("trying again")), []);
});

test("timers unlocked on list immediately report ringing entries to the kernel and reschedule near countdowns", async () => {
  const dir = mkdtempSync(join(tmpdir(), "timer-ringing-unlock-"));
  cleanup.push(() => rmSync(dir, { recursive: true, force: true }));
  writeFileSync(join(dir, "plugins.yml"), "[]\n");
  const timerData = join(dir, "data", "timer");
  mkdirSync(join(timerData, "timers.json"), { recursive: true });
  const toHost = new PassThrough();
  const fromHost = new PassThrough();
  const told = [];
  const write = (message) => toHost.write(`${JSON.stringify({ jsonrpc: "2.0", ...message })}\n`);
  createInterface({ input: fromHost }).on("line", (line) => {
    const { id, method, params } = JSON.parse(line);
    if (method === "timers.ringing") told.push(params);
    if (id !== undefined) write({ id, result: null });
  });
  const host = await startHost({ dir, builtins: BUILTINS, rpc: connect({ input: toHost, write: (text) => fromHost.write(text) }) });
  cleanup.push(() => host.stop());
  await host.settle();
  const call = (method, params) => host.serviceHub.windowCall("service.call", { service: "timers/v1", method, params }, "main");

  renameSync(join(timerData, "timers.json"), join(timerData, "timers-held"));
  writeFileSync(
    join(timerData, "timers.json"),
    JSON.stringify({
      version: 1,
      timers: [
        { id: "already", kind: "countdown", durationMs: 5000, elapsedMs: 5000, runningSince: null, alerted: true },
        { id: "soon", kind: "countdown", durationMs: 1100, elapsedMs: 0, runningSince: Date.now(), alerted: false },
      ],
    }),
  );

  await call("list", null);
  assert.ok(await until(() => told.length >= 1, 1000));
  assert.deepEqual(told[0], { timers: [{ id: "already", durationMs: 5000 }], fresh: false });
  assert.ok(await until(() => told.length >= 2, 2500));
  assert.deepEqual(told[1], {
    timers: [
      { id: "already", durationMs: 5000 },
      { id: "soon", durationMs: 1100 },
    ],
    fresh: true,
  });
});

const overdue = (id) => ({ id, kind: "countdown", durationMs: 60_000, elapsedMs: 0, runningSince: Date.now() - 120_000, alerted: false });
const savedTimers = (dir) => JSON.parse(readFileSync(join(dir, "data", "timer", "timers.json"), "utf8")).timers;

test("the kernel always knows when the running countdowns are due", async () => {
  const { standby, call } = await open();
  assert.deepEqual(standby, [{ timers: [], merged: [] }]);
  const { timer } = await call("start", { kind: "countdown", durationMs: 60_000 });
  await call("start", { kind: "stopwatch" });
  await call("start", { kind: "countdown", durationMs: 60_000, hidden: true });
  assert.ok(await until(() => standby.length === 2));
  assert.deepEqual(standby[1], { timers: [{ id: timer.id, durationMs: 60_000, dueAt: timer.runningSince + 60_000 }], merged: [] });
  await call("pause", { id: timer.id });
  assert.ok(await until(() => standby.length === 3));
  assert.deepEqual(standby[2].timers, []);
});

test("a countdown the kernel rang meanwhile is not rung again, and the kernel hears it was taken over", async () => {
  const old = overdue("old");
  let asked = 0;
  const records = () => (asked++ === 0 ? [{ id: "old", durationMs: 60_000, dueAt: old.runningSince + 60_000, outcome: "rung" }] : []);
  const { told, standby, dir, call } = await open({ version: 1, timers: [old] }, { records });
  assert.ok(await until(() => standby.length === 2));
  assert.deepEqual(standby[1], { timers: [], merged: ["old"] });
  await new Promise((resolve) => setTimeout(resolve, 100));
  assert.deepEqual(told, [{ timers: [{ id: "old", durationMs: 60_000 }], fresh: false }]);
  assert.deepEqual((await call("list", null)).timers.map(({ id, alerted }) => [id, alerted]), [["old", true]]);
  assert.equal(savedTimers(dir)[0].alerted, true);
});

test("a countdown closed or put off while the plugin was away stays that way", async () => {
  const dueAt = Date.now() + 240_000;
  let asked = 0;
  const answer = [
    { id: "closed", durationMs: 60_000, dueAt: Date.now() - 30_000, outcome: "removed" },
    { id: "later", durationMs: 360_000, dueAt, outcome: "snoozed" },
  ];
  const { told, standby, call } = await open({ version: 1, timers: [overdue("closed"), overdue("later")] }, { records: () => (asked++ === 0 ? answer : []) });
  assert.ok(await until(() => standby.length === 2));
  assert.deepEqual(standby[1], { timers: [{ id: "later", durationMs: 360_000, dueAt }], merged: ["closed", "later"] });
  assert.deepEqual((await call("list", null)).timers.map(({ id, alerted }) => [id, alerted]), [["later", false]]);
  assert.ok(await until(() => told.length === 1));
  assert.deepEqual(told, [{ timers: [], fresh: false }]);
});

test("a kernel that does not answer does not keep a countdown from ringing", async () => {
  const { told, call } = await open(undefined, { silentStandby: true });
  const { timer } = await call("start", { kind: "countdown", durationMs: 1000 });
  assert.ok(await until(() => told.length === 1, 6000));
  assert.deepEqual(told[0].timers.map(({ id }) => id), [timer.id]);
});

test("a countdown put off while the plugin was away still rings when the kernel answers late", async () => {
  const dueAt = Date.now() + 5000;
  let asked = 0;
  const { told, call } = await open({ version: 1, timers: [overdue("later")] }, {
    answerAfter: 3500,
    records: () => (asked++ === 0 ? [{ id: "later", durationMs: 360_000, dueAt, outcome: "snoozed" }] : []),
  });
  const ringing = () => told[told.length - 1]?.timers.map(({ id, durationMs }) => [id, durationMs]).join();
  assert.ok(await until(() => ringing() === "later,60000", 4000), "the plugin goes ahead with what it knows");
  assert.ok(await until(() => ringing() === "", 2000), "the record takes the ring back");
  assert.equal((await call("list", null)).timers[0].alerted, false);
  assert.ok(await until(() => ringing() === "later,360000", 4000), "it did not ring again");
  assert.ok(Date.now() >= dueAt);
});

test("a reminder for a countdown the plugin does not know is taken back", async () => {
  let asked = 0;
  const { told, standby } = await open(undefined, { records: () => (asked++ === 0 ? [{ id: "lost", durationMs: 60_000, dueAt: Date.now() - 1000, outcome: "rung" }] : []) });
  assert.ok(await until(() => standby.length === 2));
  assert.deepEqual(standby[1].merged, ["lost"]);
  assert.deepEqual(told, [{ timers: [], fresh: false }]);
});

const KERNEL_COUNTDOWNS = "kernel.countdowns/v1";

test("only the timer's host part can tell the kernel about countdowns", async () => {
  const { standby, host } = await open();
  const params = { timers: [], merged: ["someone else's"] };
  const callers = [{ plugin: "todos" }, { plugin: "@ann/countdown" }, { window: "main" }, { window: "worker", plugin: "timer" }, {}];
  for (const caller of callers) {
    await assert.rejects(host.serviceHub.invoke(KERNEL_COUNTDOWNS, "standby", params, caller), { code: "forbidden" }, JSON.stringify(caller));
  }
  assert.deepEqual(standby, [{ timers: [], merged: [] }]);
});

test("records that arrive after the timer stopped are left for the next start", async () => {
  const old = overdue("old");
  const { standby, dir, host } = await open({ version: 1, timers: [old] }, {
    answerAfter: 300,
    records: () => [{ id: "old", durationMs: 60_000, dueAt: old.runningSince + 60_000, outcome: "removed" }],
  });
  assert.ok(await until(() => standby.length === 1));
  await [...host.ctx.loader.entries()].find((entry) => entry.options.id === "timer").dispose();
  await new Promise((resolve) => setTimeout(resolve, 600));
  assert.equal(standby.length, 1);
  assert.deepEqual(savedTimers(dir).map(({ id }) => id), ["old"]);
});

test("the kernel hears the countdowns again when its service comes back", async () => {
  const { standby, call, host } = await open();
  const { timer } = await call("start", { kind: "countdown", durationMs: 60_000 });
  assert.ok(await until(() => standby.length === 2));
  const kernel = [...host.ctx.loader.entries()].find((entry) => entry.options.id === "plugin-kernel");
  await kernel.update({ disabled: true });
  assert.ok(await until(() => !host.services().some(({ name }) => name === KERNEL_COUNTDOWNS)));
  await kernel.update({ disabled: false });
  assert.ok(await until(() => standby.length === 3));
  assert.deepEqual(standby[2].timers.map(({ id }) => id), [timer.id]);
});
