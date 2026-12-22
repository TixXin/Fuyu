import assert from "node:assert/strict";
import { readFileSync, writeFileSync } from "node:fs";
import { join } from "node:path";
import { mock, test } from "node:test";
import { startHost } from "@fuyu/plugin-base/host";
import { openWindowSocket } from "../src/host/sockets.mjs";
import { verifyRpcOwnership } from "../src/host/worker-slot.mjs";
import { cleanup, eventually, manifest } from "./peer-harness.mjs";
import { config, workspace } from "./workspace.mjs";

const PAD = "@ann/pad";

const HOST = `export const inject = ["windows", "commands"];
export function apply(ctx) {
  globalThis.padWindows = ctx.windows;
  globalThis.padEvents = [];
  ctx.windows.onEvent(({ windowId, type }) => globalThis.padEvents.push([windowId, type]));
  if (globalThis.padOpens) return ctx.windows.create({ id: globalThis.padId ?? "pad", title: "Pad", width: 300, height: 200 });
}
`;

function space(host) {
  const made = workspace({
    "plugins.yml": config([{ id: `"${PAD}"`, name: "./host.mjs", extra: "  source: market\n" }]),
    [`packages/${PAD}/package.json`]: manifest(PAD, { client: { "plugin-window": "window.js" }, slots: ["plugin-window.view/v1"], inject: { required: ["windows"] } }),
    [`packages/${PAD}/icon.png`]: "",
    [`packages/${PAD}/host.mjs`]: host,
    [`packages/${PAD}/window.js`]: "export function apply() {}\n",
  });
  cleanup.push(made.remove);
  return made.dir;
}

function appWithParkedWindow() {
  const calls = [];
  const handlers = new Map();
  let parked = null;
  const rpc = {
    handle: (method, handler) => handlers.set(method, handler),
    notify() {},
    async call(method, params) {
      calls.push({ method, params });
      if (method === "pluginKernel.windowOpen") return { ...params.spec, interactiveRects: [] };
      if (method === "pluginKernel.windowClaim") return { windows: parked && params.revision === parked.revision ? [parked.info] : [] };
      if (params.action === "close") setImmediate(() => handlers.get("windowEvent")?.({ pluginId: params.pluginId, windowId: params.windowId, type: "closed" }));
      return {};
    },
  };
  const sent = (method, action) => calls.filter((call) => call.method === method && (action === undefined || call.params.action === action)).map(({ params }) => params);
  return { rpc, sent, park: (spec, moved) => (parked = { revision: spec.revision, info: { ...spec, ...moved, label: "plugin-window-1", interactiveRects: [] } }) };
}

test("a window left over from the last host is handed to its plugin again, where the user left it", async () => {
  const dir = space(HOST);
  const app = appWithParkedWindow();
  globalThis.padOpens = true;
  const first = await startHost({ dir, rpc: app.rpc });
  await first.settle();
  const [opened] = app.sent("pluginKernel.windowOpen").map(({ spec }) => spec);
  assert.ok(opened.revision, "the app can tell which version of the plugin opened the window");
  await first.stop();

  app.park(opened, { width: 512, x: 40, y: 60 });
  globalThis.padOpens = false;
  const second = await startHost({ dir, rpc: app.rpc });
  cleanup.push(() => second.stop());
  await second.settle();
  await eventually(() => globalThis.padWindows.list().length === 1, "the plugin to get its window back");
  const [back] = globalThis.padWindows.list();
  assert.deepEqual([back.id, back.title, back.width, back.height, back.x, back.y, back.visible], ["pad", "Pad", 512, 200, 40, 60, true]);
  assert.equal(app.sent("pluginKernel.windowOpen").length, 1);
  await eventually(() => globalThis.padEvents.length > 0, "the plugin to hear that its window is back");
  assert.deepEqual(globalThis.padEvents, [["pad", "restored"]]);
  assert.deepEqual(await globalThis.padWindows.close("pad"), { closed: true });
  assert.equal(app.sent("pluginKernel.windowControl", "close").at(-1).windowId, "pad");
});

test("another version, other permissions or new window code change what the plugin may take back", async () => {
  const dir = space(HOST);
  const file = join(dir, "packages", ...PAD.split("/"), "package.json");
  const code = join(dir, "packages", ...PAD.split("/"), "window.js");
  const original = JSON.parse(readFileSync(file, "utf8"));
  const seen = [];
  globalThis.padOpens = false;
  const start = async () => {
    const app = appWithParkedWindow();
    const host = await startHost({ dir, rpc: app.rpc });
    await host.settle();
    await eventually(() => app.sent("pluginKernel.windowClaim").length === 1, "the plugin to ask for its windows");
    seen.push(app.sent("pluginKernel.windowClaim")[0].revision);
    await host.stop();
  };
  await start();
  await start();
  assert.equal(seen[0], seen[1]);
  writeFileSync(file, JSON.stringify({ ...original, version: "1.0.1" }));
  await start();
  writeFileSync(file, JSON.stringify({ ...original, fuyu: { ...original.fuyu, permissions: ["windows:above-fullscreen"] } }));
  await start();
  writeFileSync(file, JSON.stringify(original));
  writeFileSync(code, "export function apply() { return null; }\n");
  await start();
  assert.equal(new Set(seen).size, 4);
});

test("a plugin worker can only take back windows of the plugins it runs", () => {
  const mine = new Set([PAD]);
  assert.equal(verifyRpcOwnership("pluginKernel.windowClaim", { pluginId: PAD, revision: "1" }, mine), true);
  assert.equal(verifyRpcOwnership("pluginKernel.windowClaim", { pluginId: "@bob/other", revision: "1" }, mine), false);
  assert.equal(verifyRpcOwnership("pluginKernel.windowClaim", {}, mine), false);
});

test("a window token of one host means nothing to the next one", async () => {
  const open = () => openWindowSocket({ origins: [], snapshot: {}, onCall: () => null });
  const [before, after] = [await open(), await open()];
  cleanup.push(() => before.close(), () => after.close());
  const binding = { window: "plugin-window", windowId: "pad", owner: PAD, shell: true };
  assert.notEqual(before.issueWindowToken(binding), after.issueWindowToken(binding));
  assert.notEqual(before.issuePluginToken(PAD), after.issuePluginToken(PAD));
});

async function restartWithPad(opensAtStart) {
  const dir = space(HOST);
  const app = appWithParkedWindow();
  globalThis.padId = "pad";
  globalThis.padOpens = true;
  const first = await startHost({ dir, rpc: app.rpc });
  await first.settle();
  await first.stop();
  app.park(app.sent("pluginKernel.windowOpen")[0].spec);
  const before = app.sent("pluginKernel.windowControl", "close").length;
  globalThis.padId = "pad-2";
  globalThis.padOpens = opensAtStart;
  const second = await startHost({ dir, rpc: app.rpc });
  cleanup.push(() => second.stop());
  await second.settle();
  await eventually(() => app.sent("pluginKernel.windowClaim").length === 2, "the plugin to ask for its windows");
  const ids = () => globalThis.padWindows.list().map(({ id }) => id).sort();
  if (!opensAtStart) await eventually(() => ids().length === 1, "the plugin to get its window back");
  return { ids, closed: () => app.sent("pluginKernel.windowControl", "close").slice(before).map(({ windowId }) => windowId) };
}

test("a plugin that opens its window under a new id on every start does not collect the old ones", async () => {
  const { ids, closed } = await restartWithPad(true);
  await eventually(() => closed().length === 1, "the window of the last run to close");
  assert.deepEqual(closed(), ["pad"]);
  assert.deepEqual(ids(), ["pad-2"]);
  await new Promise((resolve) => setTimeout(resolve, 20));
  assert.deepEqual(globalThis.padEvents, [], "the plugin is not told that a window it does not know was closed");
});

test("a new window opened shortly after the start replaces the old ones the plugin has not used", async () => {
  const { ids, closed } = await restartWithPad(false);
  await globalThis.padWindows.create({ id: "pad-2" });
  assert.deepEqual(closed(), ["pad"]);
  await new Promise((resolve) => setTimeout(resolve, 20));
  assert.ok(!globalThis.padEvents.some(([, type]) => type === "closed"));
  await globalThis.padWindows.create({ id: "pad-3" });
  assert.deepEqual(ids(), ["pad-2", "pad-3"]);
});

test("an old window stays next to a new one when the plugin uses it, or when the new one opens later", async () => {
  const used = await restartWithPad(false);
  await globalThis.padWindows.update("pad", { title: "Mine" });
  await globalThis.padWindows.create({ id: "pad-2" });
  assert.deepEqual(used.ids(), ["pad", "pad-2"]);

  const later = await restartWithPad(false);
  const now = Date.now();
  const clock = mock.method(Date, "now", () => now + 21_000);
  try {
    await globalThis.padWindows.create({ id: "pad-2" });
  } finally {
    clock.mock.restore();
  }
  assert.deepEqual(later.ids(), ["pad", "pad-2"]);
  assert.deepEqual([...used.closed(), ...later.closed()], []);
});
