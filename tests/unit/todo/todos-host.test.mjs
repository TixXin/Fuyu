import assert from "node:assert/strict";
import { mkdirSync, mkdtempSync, readFileSync, renameSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { createInterface } from "node:readline";
import { PassThrough } from "node:stream";
import { fileURLToPath } from "node:url";
import { after, test } from "node:test";
import { startHost } from "@fuyu/plugin-base/host";
import { screenshotActionsV1, todosV1 } from "@fuyu/plugin-services";
import { connect } from "../../../packages/plugin-base/src/host/rpc.mjs";
import { pluginManifest } from "../timer/desktop-widgets-service-harness.mjs";
import { fromAnswer, fromRust, paramsOf } from "../../../src/desktop/ui/features/todos/host/index.mjs";

const BUILTINS = fileURLToPath(new URL("../../../src/desktop/ui/features/", import.meta.url));

const cleanup = [];
after(async () => {
  for (const step of cleanup.reverse()) await step();
});

function fakeRust(methods) {
  const toHost = new PassThrough();
  const fromHost = new PassThrough();
  const seen = [];
  const write = (message) => toHost.write(`${JSON.stringify({ jsonrpc: "2.0", ...message })}\n`);
  createInterface({ input: fromHost }).on("line", async (line) => {
    const message = JSON.parse(line);
    seen.push(message);
    if (message.id === undefined) return;
    const method = methods[message.method];
    if (!method) return write({ id: message.id, error: { code: "no-method", message: `Rust has no method ${message.method}` } });
    try {
      write({ id: message.id, result: await method(message.params) });
    } catch (error) {
      write({ id: message.id, error: { code: error.code, message: error.message, ...(error.data ? { data: error.data } : {}) } });
    }
  });
  const rpc = connect({ input: toHost, write: (text) => fromHost.write(text) });
  return {
    rpc,
    asked: (method) => seen.filter((message) => message.method === method).map((message) => message.params),
    emit: (name, data) => write({ method: "event", params: { name, data } }),
  };
}

async function open(methods, pluginsYml = "[]\n") {
  const dir = mkdtempSync(join(tmpdir(), "todos-host-"));
  cleanup.push(() => rmSync(dir, { recursive: true, force: true }));
  writeFileSync(join(dir, "plugins.yml"), pluginsYml);
  const rust = fakeRust(methods);
  const host = await startHost({ dir, builtins: BUILTINS, rpc: rust.rpc });
  cleanup.push(() => host.stop());
  await host.settle();
  let todos;
  await host.ctx.plugin({ name: "asker", apply: (ctx) => void (todos = ctx.services.get(todosV1)) });
  return { host, rust, todos };
}

const sleep = (ms) => new Promise((resolve) => setTimeout(resolve, ms));

async function until(check, ms = 5000) {
  const deadline = Date.now() + ms;
  while (Date.now() < deadline) {
    if (await check()) return true;
    await sleep(10);
  }
  return Boolean(await check());
}

const TODO = { id: "t-1", title: "写报告", completed: false, createdAt: 10 };

test("the todos plugin provides todos/v1 and reaches Rust for every method", async () => {
  const { host, rust, todos } = await open({
    "todos.list": () => ({ date: "2026-11-16", todos: [TODO], scheduled: [], activeTodoId: null }),
    "todos.days": ({ from, to }) => ({ days: [{ date: from, total: 1, completed: 0, hasNote: false, archived: false }, { date: to, total: 0, completed: 0, hasNote: false, archived: true }] }),
    "todos.add": ({ title, project }) => ({ ...TODO, title, ...(project ? { project } : {}) }),
    "todos.update": ({ id, completed }) => ({ ...TODO, id, completed }),
    "todos.remove": ({ id }) => ({ id }),
    "todos.note": () => ({ date: "2026-11-16", note: "今天" }),
    "todos.setNote": ({ append }) => ({ date: "2026-11-16", note: `今天\n${append}` }),
  });
  assert.equal(host.status().find((plugin) => plugin.id === "todos").state, "running");
  assert.deepEqual((await todos.list({})).todos, [TODO]);
  assert.equal((await todos.days({ from: "2026-11-01", to: "2026-11-16" })).days.length, 2);
  assert.deepEqual(await todos.add({ title: "新", project: "工作" }), { ...TODO, title: "新", project: "工作" });
  assert.equal((await todos.update({ id: "t-1", completed: true })).completed, true);
  assert.deepEqual(await todos.remove({ id: "t-1" }), { id: "t-1" });
  assert.equal((await todos.note({})).note, "今天");
  assert.equal((await todos.setNote({ append: "再写一行" })).note, "今天\n再写一行");
  assert.deepEqual(rust.asked("todos.add"), [{ title: "新", project: "工作" }]);
  assert.deepEqual(rust.asked("todos.list"), [{}]);
});

test("a change saved in Rust reaches everyone who listens to todos/v1, and a burst is told as a few changes ending with the last", async () => {
  const asked = [];
  const { rust, todos } = await open({
    "todos.list": () => {
      asked.push("list");
      return { date: "2026-11-16", todos: [TODO], scheduled: [], activeTodoId: null };
    },
  });
  const heard = [];
  todos.on("changed", (change) => heard.push(change));
  rust.emit("todos.changed", { date: "2026-11-16" });
  assert.ok(await until(() => heard.length === 1, 1000));
  assert.deepEqual(heard, [{ date: "2026-11-16" }]);

  await sleep(400);
  assert.equal(heard.length, 1);
  for (let index = 0; index < 50; index += 1) rust.emit("todos.changed", { date: "2026-11-16" });
  rust.emit("todos.changed", { date: "2026-11-17" });
  assert.ok(await until(() => heard.at(-1).date === "2026-11-17", 2000));
  assert.ok(heard.length <= 4, `${heard.length} changes were told`);
  assert.deepEqual(asked, []);
});

test("writing today's note is told once the typing stops, and a to-do change is not held back by it", async () => {
  const { rust, todos } = await open({});
  const heard = [];
  todos.on("changed", (change) => heard.push(change));
  for (let index = 0; index < 20; index += 1) {
    rust.emit("todos.changed", { date: "2026-11-16", noteOnly: true });
    await sleep(40);
  }
  assert.deepEqual(heard, []);
  rust.emit("todos.changed", { date: "2026-11-16" });
  assert.ok(await until(() => heard.length === 1, 1000));
  await sleep(400);
  rust.emit("todos.changed", { date: "2026-11-17", noteOnly: true });
  assert.ok(await until(() => heard.length === 2, 4000));
  assert.deepEqual(heard, [{ date: "2026-11-16" }, { date: "2026-11-17" }]);
});

test("a market plugin in its worker thread hears todos/v1 change but never the kernel notice behind it", async () => {
  const dir = mkdtempSync(join(tmpdir(), "kernel-notices-"));
  cleanup.push(() => rmSync(dir, { recursive: true, force: true }));
  const home = join(dir, "packages/@ann/listener");
  mkdirSync(home, { recursive: true });
  const manifest = pluginManifest("@ann/listener", { slots: [], withClient: false, desktopWidgets: null, experimental: [] });
  manifest.fuyu.inject = { required: ["clients"], optional: ["kernel.notices/v1", "todos/v1"] };
  writeFileSync(join(home, "package.json"), JSON.stringify(manifest));
  writeFileSync(join(home, "icon.svg"), "<svg/>");
  writeFileSync(
    join(home, "host.mjs"),
    `const heard = [];
const service = (name, events) => ({ name, methods: {}, events });
export const inject = ["clients"];
export function apply(ctx) {
  ctx.clients.handle("heard", () => [...heard]);
  ctx.services.get(service("kernel.notices/v1", { notice: {} })).on("notice", (data) => heard.push(["notice", data]));
  ctx.services.get(service("todos/v1", { changed: {} })).on("changed", (data) => heard.push(["changed", data]));
}
`,
  );
  writeFileSync(join(dir, "plugins.yml"), '- id: "@ann/listener"\n  source: market\n');
  const rust = fakeRust({});
  const host = await startHost({ dir, builtins: BUILTINS, rpc: rust.rpc, tier: "main", memorySampling: false });
  cleanup.push(() => host.stop());
  await host.settle();
  const listener = () => host.status().find((plugin) => plugin.id === "@ann/listener");
  assert.ok(await until(() => listener()?.state === "running", 10_000), JSON.stringify(listener()));
  assert.equal(listener().tier, "worker");
  const heard = () => host.ctx.clients.call("@ann/listener", "heard", {}, "island");
  rust.emit("todos.changed", { date: "2026-11-16" });
  assert.ok(await until(async () => (await heard()).length > 0, 5000));
  await sleep(100);
  assert.deepEqual(await heard(), [["changed", { date: "2026-11-16" }]]);
});

test("Rust's errors keep their codes, and a stopped todos plugin is not-ready", async () => {
  const { host, todos } = await open({
    "todos.add": () => {
      throw Object.assign(new Error("todos.add: \"title\" must be a non-empty string"), { code: "bad-params" });
    },
    "todos.remove": () => {
      throw Object.assign(new Error("todos.remove: Todo not found."), { code: "not-found" });
    },
    "todos.list": () => {
      throw Object.assign(new Error("todos.list: the todos are kept by the island window right now"), { code: "unavailable" });
    },
  });
  await assert.rejects(todos.add({ title: "" }), { code: "bad-params" });
  await assert.rejects(todos.remove({ id: "x" }), { code: "not-found" });
  await assert.rejects(todos.list({}), (error) => error.code === "unavailable" && error.data.reason === "unavailable");
  [...host.ctx.loader.entries()].find((candidate) => candidate.options.id === "todos").update({ disabled: true });
  assert.ok(await until(() => !host.services().some((service) => service.name === "todos/v1")));
  await assert.rejects(todos.list({}), { code: "not-ready" });
});

test("the window's answers turn into the same results and codes as the host's", async () => {
  assert.deepEqual(await fromAnswer("add", { ok: true, data: TODO }), TODO);
  await assert.rejects(fromAnswer("add", { ok: false, status: 400, error: "bad title" }), (error) => error.code === "bad-params" && error.message.includes("bad title") && error.data.error === "bad title" && error.data.status === 400);
  await assert.rejects(fromAnswer("remove", { ok: false, status: 404, error: "Todo not found." }), { code: "not-found" });
  await assert.rejects(fromAnswer("list", { ok: false, status: 503, error: "off" }), { code: "not-ready" });
  await assert.rejects(fromAnswer("list", undefined), { code: "failed" });
  assert.deepEqual(paramsOf(undefined), {});
  assert.deepEqual(paramsOf(["x"]), {});
  assert.equal(fromRust({ code: "inactive", message: "off" }).code, "peer-gone");
  assert.equal(fromRust({ code: "timeout", message: "late" }).code, "timeout");
  assert.equal(fromRust("plain").data.reason, "failed");
});

test("todos still provides todos/v1 when screenshot is disabled, and attaches screenshot actions once screenshot is enabled", async () => {
  const { host, todos } = await open(
    {
      "todos.list": () => ({ date: "2026-11-16", todos: [TODO], scheduled: [], activeTodoId: null }),
    },
    "- id: screenshot\n  disabled: true\n",
  );
  assert.equal(host.status().find((plugin) => plugin.id === "todos").state, "running");
  assert.ok(host.services().some((service) => service.name === "todos/v1"));
  let consumerRan = false;
  await host.ctx.plugin({
    name: "todo-consumer",
    inject: ["todos/v1"],
    apply() {
      consumerRan = true;
    },
  });
  assert.ok(await until(() => consumerRan));
  assert.deepEqual((await todos.list({})).todos, [TODO]);

  const screenshotEntry = [...host.ctx.loader.entries()].find((candidate) => candidate.options.id === "screenshot");
  screenshotEntry.update({ disabled: false });
  assert.ok(await until(() => host.services().some((service) => service.name === "screenshot.actions/v1")));
  let actions;
  await host.ctx.plugin({ name: "actions-asker", apply: (ctx) => void (actions = ctx.services.get(screenshotActionsV1)) });
  assert.ok(
    await until(async () => {
      const ids = ((await actions.list({})).actions ?? []).map((item) => item.id);
      return ids.includes("todos.note") && ids.includes("todos.todo");
    }),
  );

  screenshotEntry.update({ disabled: true });
  assert.ok(await until(() => !host.services().some((service) => service.name === "screenshot.actions/v1")));
  assert.equal(host.status().find((plugin) => plugin.id === "todos").state, "running");
  assert.deepEqual((await todos.list({})).todos, [TODO]);
});

test("todos host tracks focus countdowns without any window, credits Rust on due or stop, and syncs holiday marks", async () => {
  const { createHostFocusTracker } = await import("../../../src/desktop/ui/features/todos/host/focusTimer.mjs");
  const { mkdtempSync: mkdtemp, rmSync: rm } = await import("node:fs");
  const dataDir = mkdtemp(join(tmpdir(), "todos-focus-"));
  cleanup.push(() => rm(dataDir, { recursive: true, force: true }));

  const timers = new Map();
  const dueListeners = new Set();
  const state = { at: 1_000 };
  let seq = 0;
  const fakeTimers = {
    list: () => ({ timers: [...timers.values()], at: state.at }),
    start: ({ durationMs }) => {
      const id = `timer-${++seq}`;
      const timer = { id, kind: "countdown", durationMs, elapsedMs: 0, runningSince: state.at, alerted: false };
      timers.set(id, timer);
      return { timer };
    },
    remove: ({ id }) => ({ removed: timers.delete(id) }),
    on: (event, fn) => {
      if (event === "due") dueListeners.add(fn);
      return () => dueListeners.delete(fn);
    },
  };
  const credited = [];
  const tracker = createHostFocusTracker({
    timers: fakeTimers,
    dataDir,
    creditFocus: (todoId, minutes, kind) => {
      credited.push({ todoId, minutes, kind });
    },
  });

  const firstId = await tracker.startFocus("todo-1", 25);
  assert.equal(firstId, "timer-1");
  for (const fn of dueListeners) {
    fn({ timer: { id: firstId, kind: "countdown", durationMs: 25 * 60_000, elapsedMs: 25 * 60_000, runningSince: null, alerted: true } });
  }
  assert.deepEqual(credited, [{ todoId: "todo-1", minutes: 25, kind: "due" }]);

  await tracker.startFocus("todo-2", 25);
  state.at += 12 * 60_000 + 30_000;
  await tracker.stopFocus("todo-2", "stopped");
  assert.deepEqual(credited.at(-1), { todoId: "todo-2", minutes: 12, kind: "stopped" });
  assert.equal(timers.has("timer-2"), false);

  const thirdId = await tracker.startFocus("todo-3", 20);
  tracker.dispose();
  timers.set(thirdId, { ...timers.get(thirdId), elapsedMs: 20 * 60_000, runningSince: null, alerted: true });
  const reloaded = createHostFocusTracker({
    timers: fakeTimers,
    dataDir,
    creditFocus: (todoId, minutes, kind) => {
      credited.push({ todoId, minutes, kind });
    },
  });
  await reloaded.reconcile();
  assert.deepEqual(credited.at(-1), { todoId: "todo-3", minutes: 20, kind: "due" });
  reloaded.dispose();

  const { rust } = await open({
    "calendar.events": () => ({
      events: [
        {
          uid: "h-1",
          title: "国庆节（休）",
          startMs: new Date(2026, 9, 1, 0, 0, 0).getTime(),
          endMs: new Date(2026, 9, 2, 0, 0, 0).getTime(),
          allDay: true,
        },
        {
          uid: "w-1",
          title: "调休（班）",
          startMs: new Date(2026, 9, 10, 0, 0, 0).getTime(),
          endMs: new Date(2026, 9, 11, 0, 0, 0).getTime(),
          allDay: true,
        },
      ],
      problems: [],
      fetchedAt: 1,
      fromMs: 0,
      toMs: 0,
      sourceCount: 1,
    }),
    "todos.setHolidayMarks": () => true,
  });
  assert.ok(await until(() => rust.asked("todos.setHolidayMarks").length > 0));
  assert.deepEqual(rust.asked("todos.setHolidayMarks")[0], {
    marks: { "2026-10-01": "off", "2026-10-10": "work" },
  });
});

test("focus sessions started while their file is locked flush on stop and reconcile overdue entries on retry", async (t) => {
  const real = globalThis.setTimeout;
  const retries = [];
  globalThis.setTimeout = (run, ms, ...args) => {
    if (ms === 60_000) retries.push(run);
    return real(run, ms, ...args);
  };
  t.after(() => {
    globalThis.setTimeout = real;
  });

  const dir = mkdtempSync(join(tmpdir(), "todos-focus-locked-"));
  cleanup.push(() => rmSync(dir, { recursive: true, force: true }));
  writeFileSync(join(dir, "plugins.yml"), "[]\n");
  const todosData = join(dir, "data", "todos");
  const timerData = join(dir, "data", "timer");
  mkdirSync(todosData, { recursive: true });
  mkdirSync(timerData, { recursive: true });
  const sessionsFile = join(todosData, "focus-sessions.json");
  const timersFile = join(timerData, "timers.json");
  writeFileSync(
    timersFile,
    JSON.stringify({ version: 1, timers: [{ id: "t0", kind: "countdown", durationMs: 600_000, elapsedMs: 600_000, runningSince: null, alerted: true }] }),
  );
  mkdirSync(sessionsFile);

  const credited = [];
  const rust = fakeRust({
    "todos.creditFocus": (params) => {
      credited.push(params);
      return {};
    },
  });
  const host = await startHost({ dir, builtins: BUILTINS, rpc: rust.rpc });
  cleanup.push(() => host.stop());
  await host.settle();
  const listTimers = () => host.serviceHub.windowCall("service.call", { service: "timers/v1", method: "list", params: null }, "main");
  const todosEntry = () => [...host.ctx.loader.entries()].find((candidate) => candidate.options.id === "todos");

  rust.emit("todos.focus", { action: "start", todoId: "todo-new", minutes: 5 });
  assert.ok(await until(async () => (await listTimers()).timers.length === 2));
  const startedId = (await listTimers()).timers.find((entry) => entry.id !== "t0").id;
  renameSync(sessionsFile, `${sessionsFile}.held1`);
  writeFileSync(sessionsFile, JSON.stringify({ t0: { todoId: "todo-old", minutes: 10 } }));
  todosEntry().update({ disabled: true });
  assert.ok(await until(() => !host.services().some((service) => service.name === "todos/v1")));

  const savedOnStop = JSON.parse(readFileSync(sessionsFile, "utf8"));
  assert.deepEqual(savedOnStop[startedId], { todoId: "todo-new", minutes: 5 });
  assert.deepEqual(savedOnStop.t0, { todoId: "todo-old", minutes: 10 });

  await host.serviceHub.windowCall("service.call", { service: "timers/v1", method: "remove", params: { id: startedId } }, "main");
  const fullSessions = JSON.stringify({ t0: { todoId: "todo-old", minutes: 10 } });
  rmSync(sessionsFile, { force: true });
  rmSync(`${sessionsFile}.bak`, { force: true });
  mkdirSync(sessionsFile);
  retries.length = 0;

  todosEntry().update({ disabled: false });
  assert.ok(await until(() => host.services().some((service) => service.name === "todos/v1")));
  renameSync(sessionsFile, `${sessionsFile}.held2`);
  writeFileSync(sessionsFile, fullSessions);
  retries.splice(0).forEach((run) => run());
  assert.ok(await until(() => credited.length === 1, 2000));
  assert.deepEqual(credited, [{ todoId: "todo-old", minutes: 10, kind: "due" }]);
  assert.deepEqual(JSON.parse(readFileSync(sessionsFile, "utf8")), {});
});
