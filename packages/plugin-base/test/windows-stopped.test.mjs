import assert from "node:assert/strict";
import { test } from "node:test";
import { connectHost } from "@fuyu/plugin-base/client";
import { startHost } from "@fuyu/plugin-base/host";
import { cleanup, eventually, launch, manifest, window as openWindow } from "./peer-harness.mjs";
import { open } from "./window-identity-harness.mjs";
import { sleep, workspace } from "./workspace.mjs";

const PAD = "@ann/pad";
const OPENS = `export const inject = ["windows"];
export function apply(ctx) {
  return ctx.windows.create({ id: "pad", title: "Pad", width: 300, height: 200 });
}
`;

const ASKED = `export const inject = ["windows", "clients"];
export function apply(ctx) {
  ctx.clients.handle("open", ({ id }) => ctx.windows.create({ id, title: id, width: 300, height: 200 }));
  ctx.clients.handle("close", ({ id }) => ctx.windows.close(id));
  ctx.clients.handle("list", () => ctx.windows.list().map(({ id }) => id));
}
`;
const ALWAYS_NEW = OPENS.replace('"pad"', "`pad-${process.hrtime.bigint()}`");

const listed = (extra = "", source = "market") => `- id: "${PAD}"\n  source: ${source}\n${extra}`;

const files = (id, host, app = {}) => ({
  [`packages/${id}/package.json`]: manifest(id, { client: { "plugin-window": "window.js" }, slots: ["plugin-window.view/v1"], inject: { required: ["windows"] }, ...app }),
  [`packages/${id}/icon.png`]: "",
  [`packages/${id}/host.mjs`]: host,
  [`packages/${id}/window.js`]: "export function apply() {}\n",
});

function space(app = {}, list = listed(), host = OPENS, more = {}) {
  const made = workspace({ "plugins.yml": list, ...files(PAD, host, app), ...more });
  cleanup.push(made.remove);
  return made;
}

function appWindows() {
  const open = new Map();
  const calls = [];
  let hold = null;
  return {
    open,
    calls,
    holdOpening: () => new Promise((resolve) => (hold = resolve)),
    async answer(method, params) {
      calls.push([method, params?.action ?? null]);
      if (method === "pluginKernel.windowOpen") {
        if (hold) {
          await new Promise((resolve) => {
            hold(resolve);
            hold = null;
          });
        }
        open.set(`${params.spec.pluginId} ${params.spec.windowId}`, { spec: params.spec, released: false });
        return { ...params.spec, interactiveRects: [] };
      }
      const own = [...open].filter(([key]) => key.startsWith(`${params?.pluginId} `)).map(([, item]) => item);
      if (method === "pluginKernel.windowClaim") {
        const back = own.filter(({ spec, released }) => released && spec.revision === params.revision);
        for (const item of back) item.released = false;
        return { windows: back.map(({ spec }) => ({ ...spec, interactiveRects: [] })) };
      }
      if (method === "pluginKernel.windowControl" && params.action === "release") for (const item of own) item.released = true;
      if (method === "pluginKernel.windowControl" && params.action === "closeAll") for (const key of [...open.keys()]) if (key.startsWith(`${params.pluginId} `)) open.delete(key);
      if (method === "pluginKernel.windowControl" && params.action === "close") open.delete(`${params.pluginId} ${params.windowId}`);
      return {};
    },
  };
}

async function start(made) {
  const app = appWindows();
  const host = await startHost({ dir: made.dir, tier: "main", memorySampling: false, rpc: { handle() {}, notify() {}, call: app.answer } });
  cleanup.push(() => host.stop());
  await host.settle();
  await eventually(() => app.open.size === 1, "the worker plugin to open its window");
  await eventually(() => host.status().find(({ id }) => id === PAD)?.state === "running", "the plugin to run");
  return { host, app };
}

const stateOf = (host, id) => host.status().find((item) => item.id === id)?.state;
const slotOf = (host, id) => [...host.workerPool.slots.values()].find(({ assigned }) => assigned.has(id));

async function crash(host, id) {
  const before = slotOf(host, id);
  host.workerPool.handleSlotCrash(before, "blocked", "stuck");
  await eventually(() => slotOf(host, id) && slotOf(host, id) !== before && stateOf(host, id) === "running", "the plugin to start again");
}

async function startAsked(ids, workerPoolOptions = {}) {
  const [, ...others] = ids;
  const list = ids.map((id) => listed().replace(PAD, id)).join("");
  const made = space({}, list, ASKED, Object.assign({}, ...others.map((id) => files(id, ASKED))));
  const app = appWindows();
  const host = await startHost({ dir: made.dir, tier: "main", memorySampling: false, workerPoolOptions, rpc: { handle() {}, notify() {}, call: app.answer } });
  cleanup.push(() => host.stop());
  await host.settle();
  await eventually(() => ids.every((id) => stateOf(host, id) === "running"), "the plugins to run");
  const ask = (id, method, params = {}) => host.ctx.clients.call(id, method, params, "island");
  for (const id of ids) await ask(id, "open", { id: "pad" });
  return { app, host, ask };
}

async function startWithProcess() {
  const made = space({ isolation: "process" });
  const app = appWindows();
  const main = launch(made.dir, ["--tier", "main"]);
  main.onRequest(app.answer);
  const ready = await main.next(({ method }) => method === "ready");
  const { token } = await main.call("isolated.issue", { plugin: PAD });
  const child = (method, params) => main.call("isolated.rpc", { token, method, params });
  await child("isolated.state", { plugins: [{ id: PAD, state: "running" }] });
  return { app, main, child, ready };
}

for (const [how, before, after] of [
  ["turned off", listed(), listed("  disabled: true\n")],
  ["removed", listed(), "[]\n"],
  ["no longer trusted", listed("  trusted: true\n", "manual"), listed("", "manual")],
]) {
  test(`the windows of a worker plugin close when it is ${how}`, async () => {
    const made = space({}, before);
    const { host, app } = await start(made);
    made.write({ "plugins.yml": after });
    await host.reapplyConfig();
    await eventually(() => app.open.size === 0, `the window to close once the plugin is ${how}`);
  });
}

test("a window that was still opening when its plugin was turned off closes as well", async () => {
  const made = space({}, "[]\n");
  const app = appWindows();
  const host = await startHost({ dir: made.dir, tier: "main", memorySampling: false, rpc: { handle() {}, notify() {}, call: app.answer } });
  cleanup.push(() => host.stop());
  await host.settle();
  const opening = app.holdOpening();
  made.write({ "plugins.yml": listed() });
  void host.reapplyConfig();
  const finish = await opening;
  made.write({ "plugins.yml": listed("  disabled: true\n") });
  await host.reapplyConfig();
  await eventually(() => !host.workerPool.isManaged(PAD), "the plugin to be turned off");
  finish();
  await eventually(() => app.calls.some(([method]) => method === "pluginKernel.windowOpen"), "the window to open late");
  await eventually(() => app.calls.at(-1)?.[1] === "closeAll" && app.open.size === 0, "the late window to close");
});

test("a worker crash keeps the windows of a plugin that starts again, and closes those of a plugin that stays off", async () => {
  const { host, app } = await start(space());
  const slot = () => [...host.workerPool.slots.values()].find(({ assigned }) => assigned.has(PAD));
  const first = slot();
  host.workerPool.handleSlotCrash(first, "blocked", "stuck");
  await eventually(() => slot() && slot() !== first && host.status().find(({ id }) => id === PAD)?.state === "running", "the plugin to start again");
  await sleep(50);
  assert.ok(!app.calls.some(([, action]) => action === "closeAll"));
  assert.equal(app.open.size, 1);

  host.workerPool.handleSlotCrash(slot(), "hang", "stuck");
  await eventually(() => host.status().find(({ id }) => id === PAD)?.state === "auto-disabled", "the plugin to be paused");
  await eventually(() => app.open.size === 0, "the windows of the paused plugin to close");
});

test("a plugin that starts again after a worker crash knows its open window and can close it", async () => {
  const { app, host, ask } = await startAsked([PAD]);
  await crash(host, PAD);
  await eventually(async () => (await ask(PAD, "list")).length === 1, "the plugin to get its window back");
  assert.equal(app.open.size, 1);
  assert.deepEqual(await ask(PAD, "close", { id: "pad" }), { closed: true });
  assert.equal(app.open.size, 0);
});

test("a plugin that opens a window under a new id at every start does not pile them up when its worker crashes", async () => {
  const { host, app } = await start(space({}, listed(), ALWAYS_NEW));
  const [first] = app.open.keys();
  await crash(host, PAD);
  await eventually(() => app.open.size > 0 && !app.open.has(first), "the window of the crashed run to give way");
  assert.equal(app.open.size, 1);
});

test("a window survives the move out of quarantine after a worker crash", async () => {
  const other = "@ann/other";
  const { app, host, ask } = await startAsked([PAD, other], { maxWorkers: 1, quarantineTtlMs: 3_600_000 });
  await crash(host, PAD);
  await eventually(() => host.workerPool.slots.size === 2 && stateOf(host, other) === "running", "the crashed plugin to run apart");
  host.workerPool.quarantined.clear();
  await host.workerPool.requestSync();
  await eventually(() => host.workerPool.slots.size === 1 && [PAD, other].every((id) => stateOf(host, id) === "running"), "the workers to be joined again");
  for (const id of [PAD, other]) await eventually(async () => (await ask(id, "list")).length === 1, `${id} to have its window`);
  assert.equal(app.open.size, 2);
  assert.ok(!app.calls.some(([, action]) => action === "close" || action === "closeAll"), JSON.stringify(app.calls));
});

test("a plugin with a process of its own gets its window back when an overloaded process starts again", async () => {
  const { app, main, child } = await startWithProcess();
  await child("rpc.call", { method: "pluginKernel.windowOpen", params: { spec: { pluginId: PAD, windowId: "pad", revision: "1" } } });
  const issued = await main.call("window.issue", { plugin: PAD, windowId: "pad" });
  const seen = [];
  const shell = connectHost({ resolve: async () => issued, window: "plugin-window", open, onSnapshot: ({ plugins }, { fresh }) => seen.push([plugins.find(({ id }) => id === PAD)?.state, fresh]) });
  cleanup.push(() => shell.close());
  await eventually(() => seen.length > 0, "the window to connect");
  await main.call("isolated.down", { plugin: PAD, kind: "overloaded", reason: "busy" });
  await eventually(() => app.calls.some(([, action]) => action === "release"), "the window to wait for the plugin");
  await eventually(() => seen.at(-1)[0] === "loading", "the window to hear that its plugin starts again");
  const { token } = await main.call("isolated.issue", { plugin: PAD });
  const claimed = await main.call("isolated.rpc", { token, method: "rpc.call", params: { method: "pluginKernel.windowClaim", params: { pluginId: PAD, revision: "1" } } });
  assert.deepEqual(claimed.windows.map(({ windowId }) => windowId), ["pad"]);
  assert.equal(shell.state, "open");
  assert.equal(seen.filter(([, fresh]) => fresh).length, 1, "the waiting window was never cut off");
});

test("a plugin worker leaves its windows alone when the whole host stops", async () => {
  const { host, app } = await start(space());
  await host.stop();
  assert.ok(!app.calls.some(([, action]) => action === "closeAll"));
});

test("a plugin with a process of its own keeps its windows when the whole host stops", async () => {
  const { app, main, child } = await startWithProcess();
  await child("rpc.call", { method: "pluginKernel.windowOpen", params: { spec: { pluginId: PAD, windowId: "pad" } } });
  await main.call("stop");
  await main.exited;
  assert.ok(!app.calls.some(([, action]) => action === "closeAll"));
});

test("a plugin with a process of its own loses its windows and gets no new window token once it is paused", async () => {
  const { app, main, child, ready } = await startWithProcess();
  const status = await openWindow(ready.params.windows.port, ready.params.windows.token);
  await child("rpc.call", { method: "pluginKernel.windowOpen", params: { spec: { pluginId: PAD, windowId: "pad" } } });
  assert.equal(app.open.size, 1);
  assert.match((await main.call("window.issue", { plugin: PAD, windowId: "pad" })).token, /^[0-9a-f]{64}$/);

  await main.call("isolated.down", { plugin: PAD, kind: "crash", reason: "gone" });
  await eventually(async () => (await status("status")).find(({ id }) => id === PAD)?.state === "auto-disabled", "the plugin to be paused");
  await eventually(() => app.open.size === 0, "its window to close");
  await assert.rejects(main.call("window.issue", { plugin: PAD, windowId: "pad" }), { code: "not-ready" });
  await assert.rejects(main.call("window.issue", { plugin: "@bob/unknown", windowId: "pad" }), { code: "not-ready" });
});

test("a plugin in the main host leaves its windows alone when the whole host stops, and closes them when only it stops", async () => {
  const run = async () => {
    const made = space();
    const app = appWindows();
    const host = await startHost({ dir: made.dir, enableWorkerPool: false, memorySampling: false, rpc: { handle() {}, notify() {}, call: app.answer } });
    cleanup.push(() => host.stop());
    await host.settle();
    await eventually(() => app.open.size === 1, "the plugin to open its window");
    return { made, app, host };
  };
  const whole = await run();
  await whole.host.stop();
  await sleep(50);
  assert.equal(whole.app.open.size, 1);

  const alone = await run();
  alone.made.write({ "plugins.yml": listed("  disabled: true\n") });
  await alone.host.reapplyConfig();
  await eventually(() => alone.app.open.size === 0, "the window of the stopped plugin to close");
});
