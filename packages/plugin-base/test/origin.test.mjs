import assert from "node:assert/strict";
import { join } from "node:path";
import { test } from "node:test";
import { startHost } from "@fuyu/plugin-base/host";
import { defineService } from "@fuyu/plugin-base/services";
import { cleanup, manifest } from "./peer-harness.mjs";
import { config, workspace } from "./workspace.mjs";

const NOTES = "@ann/notes";
const GALLERY = "@ann/gallery";
const probeV1 = defineService("ann.probe/v1", { methods: { ask: true } });

const NOTES_HOST = `
export const inject = ["commands"];
export function apply(ctx) {
  ctx.commands.register("save", () => void globalThis.originProbe.push(ctx.services.startedByUser()));
}
`;

const SLEEPER_HOST = `
export const inject = ["commands"];
export function apply(ctx) {
  const seen = (at) => globalThis.originProbe.push([at, ctx.services.startedByUser()]);
  seen("apply");
  ctx.setTimeout(() => seen("apply timer"), 0);
  const ticking = ctx.setInterval(() => {
    seen("interval");
    ticking();
  }, 1);
  ctx.commands.register("go", async () => {
    seen("command");
    ctx.setTimeout(() => seen("command timer"), 0);
    await ctx.sleep(30);
    seen("after sleep");
  });
}
`;

const VIEW_HOST = `
export const inject = ["commands"];
export function apply(ctx) {
  ctx.commands.view("pick", () => ({ type: "detail", markdown: "x" }));
  ctx.commands.onAction("pick", () => ({ handoff: { payload: { type: "text/plain", text: "hi" }, target: { plugin: "${NOTES}", command: "save" } } }));
}
`;

async function open(rpc) {
  globalThis.originProbe = [];
  const space = workspace({
    "app/builtins.json": JSON.stringify({ format: 1, plugins: [{ id: "shelf", kind: "builtin", root: "shelf", host: "index.mjs" }, { id: "sleeper", kind: "builtin", root: "sleeper", host: "index.mjs", activation: ["command:go"] }] }),
    "app/shelf/index.mjs": VIEW_HOST,
    "app/sleeper/index.mjs": SLEEPER_HOST,
    [`data/packages/${NOTES}/package.json`]: manifest(NOTES, {
      surfaces: ["macos-widget"],
      commands: [{ id: "save", title: { "zh-CN": "保存", en: "Save" }, accepts: ["text/plain"], surfaces: ["macos-widget"] }],
    }),
    [`data/packages/${NOTES}/icon.png`]: "",
    [`data/packages/${NOTES}/host.mjs`]: NOTES_HOST,
    [`data/packages/${GALLERY}/package.json`]: manifest(GALLERY, { commands: [{ id: "pick", title: { "zh-CN": "挑选", en: "Pick" }, mode: "view" }] }),
    [`data/packages/${GALLERY}/icon.png`]: "",
    [`data/packages/${GALLERY}/host.mjs`]: VIEW_HOST,
    "data/plugins.yml": config([
      { id: `"${NOTES}"`, name: "./notes.mjs", extra: "  source: market\n" },
      { id: `"${GALLERY}"`, name: "./gallery.mjs", extra: "  source: market\n" },
    ]),
  });
  cleanup.push(space.remove);
  const host = await startHost({ dir: join(space.dir, "data"), builtins: join(space.dir, "app"), tier: "main", enableWorkerPool: false, ...(rpc ? { rpc } : {}) });
  cleanup.push(() => host.stop());
  await host.settle();
  const calling = (caller) => (service, method, params) => host.serviceHub.invoke(service, method, params, caller);
  return { host, asUser: calling({ window: "island" }), asPlugin: calling({ plugin: GALLERY }) };
}

const taken = () => globalThis.originProbe.splice(0);

test("intents/v1 passes the user's mark on to the command, and a plugin's call stays unmarked", async () => {
  const { asUser, asPlugin } = await open();
  const params = { plugin: NOTES, command: "save", payload: { type: "text/plain", text: "hi" } };
  await asUser("intents/v1", "dispatch", params);
  assert.deepEqual(taken(), [true]);
  await asPlugin("intents/v1", "dispatch", params);
  assert.deepEqual(taken(), [false]);
});

test("a handoff keeps the user's mark only when the view belongs to a built-in plugin", async () => {
  const { asUser, asPlugin } = await open();
  const press = async (call, plugin) => {
    const { viewId } = await call("commands/v1", "view", { plugin, command: "pick" });
    await call("commands/v1", "action", { plugin, command: "pick", viewId, action: "go" });
    return taken();
  };
  assert.deepEqual(await press(asUser, "shelf"), [true]);
  assert.deepEqual(await press(asPlugin, "shelf"), [false]);
  assert.deepEqual(await press(asUser, GALLERY), [false], "the plugin picked the target and the text, not the user");
});

test("a press on a macOS widget counts as the user's", async () => {
  const handlers = new Map();
  const rpc = { handle: (method, handler) => void handlers.set(method, handler), call: async () => null, notify: () => undefined };
  await open(rpc);
  await handlers.get("macosWidgetAction")({ pluginId: NOTES, command: "save" });
  assert.deepEqual(taken(), [true]);
});

test("a plugin the user's call wakes does not take the mark into its start or its timers", async () => {
  const { asUser } = await open();
  await asUser("commands/v1", "run", { plugin: "sleeper", command: "go" });
  const seen = Object.fromEntries(taken());
  assert.deepEqual(seen, { apply: false, "apply timer": false, interval: false, command: true, "command timer": false, "after sleep": true });
});

test("calls that wait for the same plugin to wake each keep their own mark", async () => {
  const { host, asUser, asPlugin } = await open();
  const hub = host.serviceHub;
  const activate = hub.activate;
  let wake;
  const waking = new Promise((resolve) => (wake = resolve));
  hub.activate = (name) => (name === probeV1.name ? waking : (activate?.(name) ?? null));
  const calls = [asPlugin, asUser, asPlugin, asUser].map((call) => call(probeV1.name, "ask", {}));
  await host.ctx.plugin({ name: "probe", apply: (ctx) => void ctx.services.provide(probeV1, { ask: async () => (await null, ctx.services.startedByUser()) }) });
  wake();
  assert.deepEqual(await Promise.all(calls), [false, true, false, true]);
});
