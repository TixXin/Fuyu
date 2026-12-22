import assert from "node:assert/strict";
import { test } from "node:test";
import { startHost } from "@fuyu/plugin-base/host";
import { cleanup, eventually, launch, manifest, window as openWindow } from "./peer-harness.mjs";
import { sleep, workspace } from "./workspace.mjs";

const PAD = "@ann/pad";
const OPENS = `export const inject = ["windows"];
export function apply(ctx) {
  return ctx.windows.create({ id: "pad", title: "Pad", width: 300, height: 200 });
}
`;

const listed = (extra = "", source = "market") => `- id: "${PAD}"\n  source: ${source}\n${extra}`;

function space(app = {}, list = listed()) {
  const made = workspace({
    "plugins.yml": list,
    [`packages/${PAD}/package.json`]: manifest(PAD, { client: { "plugin-window": "window.js" }, slots: ["plugin-window.view/v1"], inject: { required: ["windows"] }, ...app }),
    [`packages/${PAD}/icon.png`]: "",
    [`packages/${PAD}/host.mjs`]: OPENS,
    [`packages/${PAD}/window.js`]: "export function apply() {}\n",
  });
  cleanup.push(made.remove);
  return made;
}

function appWindows() {
  const open = new Set();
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
        open.add(`${params.spec.pluginId} ${params.spec.windowId}`);
        return { ...params.spec, interactiveRects: [] };
      }
      if (method === "pluginKernel.windowClaim") return { windows: [] };
      if (method === "pluginKernel.windowControl" && params.action === "closeAll") for (const key of [...open]) if (key.startsWith(`${params.pluginId} `)) open.delete(key);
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
