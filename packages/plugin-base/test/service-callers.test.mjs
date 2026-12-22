import assert from "node:assert/strict";
import { once } from "node:events";
import { existsSync } from "node:fs";
import { join } from "node:path";
import { test } from "node:test";
import WebSocket from "ws";
import { WINDOW_RULES_FILE, startHost } from "@fuyu/plugin-base/host";
import { WINDOW_PROTOCOL } from "@fuyu/plugin-base/protocol";
import { pluginWindowsV1 } from "@fuyu/plugin-base/services";
import { PEER_WINDOW } from "../src/protocol.mjs";
import { IsolatedProcessHub } from "../src/host/isolated-hub.mjs";
import { PeerHub } from "../src/host/peer.mjs";
import { subscriberId } from "../src/host/service-interest.mjs";
import { RESTRICTED_BLOCKED_SERVICE_SET } from "../src/host/tiers.mjs";
import { openWindowSocket } from "../src/host/sockets.mjs";
import { WorkerPoolHub } from "../src/host/worker-pool.mjs";
import { cleanup, eventually, manifest } from "./peer-harness.mjs";
import { config, workspace } from "./workspace.mjs";

const NOTES = "@ann/notes";
const MARKET = "@ann/market";
const HAND = "@ann/hand";

const NOTES_HOST = `
export const inject = ["commands", "windows"];
export async function apply(ctx) {
  ctx.commands.register("save", (args) => ({ saved: args?.payload?.text ?? null }));
  ctx.commands.view("find", ({ query }) => ({ type: "detail", markdown: "private " + query }));
  ctx.commands.onAction("find", async ({ viewId }) => {
    await ctx.commands.update(viewId, { appendMarkdown: " more" });
    return { message: "private answer" };
  });
  await ctx.windows.create({ id: "pad", title: "private title" });
}
`;

const MARKET_HOST = `
export const inject = ["windows"];
export async function apply(ctx) {
  await ctx.windows.create({ id: "main", title: "market" });
}
`;

const HAND_HOST = `export function apply() {}\n`;

async function openHost(options = {}) {
  const pkg = (id, host, app = {}) => ({
    [`packages/${id}/package.json`]: manifest(id, app),
    [`packages/${id}/icon.png`]: "",
    [`packages/${id}/host.mjs`]: host,
  });
  const space = workspace({
    ...pkg(NOTES, NOTES_HOST, {
      commands: [
        { id: "save", title: { "zh-CN": "保存", en: "Save" }, accepts: ["text/plain"] },
        { id: "find", title: { "zh-CN": "查找", en: "Find" }, mode: "view", accepts: ["text/plain"] },
      ],
    }),
    ...pkg(MARKET, MARKET_HOST),
    ...pkg(HAND, HAND_HOST, { commands: [{ id: "own", title: { "zh-CN": "自己的", en: "Own" }, mode: "view", accepts: ["text/plain"] }] }),
    "plugins.yml": config([
      { id: `"${NOTES}"`, name: "./notes.mjs", extra: "  source: market\n" },
      { id: `"${MARKET}"`, name: "./market.mjs", extra: "  source: market\n" },
      { id: `"${HAND}"`, name: "./hand.mjs", extra: "  source: manual\n" },
    ]),
  });
  cleanup.push(space.remove);
  const host = await startHost({ dir: space.dir, tier: "main", enableWorkerPool: false, ...options });
  cleanup.push(() => host.stop());
  await host.settle();
  assert.deepEqual(host.restrictedIds(), [HAND]);
  host.peer.attach({ peerConnected: () => false, publish() {} }, host.restrictedIds);
  return { host, dir: space.dir };
}

const from = (host, window, plugin) => (service, method, params) => host.serviceHub.callFromWindow({ service, method, params }, window, plugin);

test("a hand-installed plugin can only open, act on and close its own command views, from its host part and from its window part", async () => {
  const { host } = await openHost();
  const app = from(host, "main");
  const opened = await app("commands/v1", "view", { plugin: NOTES, command: "find", query: "q" });

  for (const window of [PEER_WINDOW, "main"]) {
    const hand = from(host, window, HAND);
    const other = { plugin: NOTES, command: "find" };
    await assert.rejects(hand("commands/v1", "run", { plugin: NOTES, command: "save" }), { code: "forbidden" }, `run from ${window}`);
    await assert.rejects(hand("commands/v1", "view", { ...other, query: "q" }), { code: "forbidden" }, `view from ${window}`);
    await assert.rejects(hand("commands/v1", "view", { ...other, viewId: opened.viewId }), { code: "forbidden" }, `refresh from ${window}`);
    await assert.rejects(hand("commands/v1", "action", { ...other, viewId: opened.viewId, action: "go" }), { code: "forbidden" }, `action from ${window}`);
    await assert.rejects(hand("commands/v1", "action", { plugin: HAND, command: "own", viewId: opened.viewId, action: "go" }), { code: "not-found" }, `borrowed view from ${window}`);
    assert.deepEqual(await hand("commands/v1", "closeView", { viewId: opened.viewId }), { closed: false }, `closeView from ${window}`);
    await assert.rejects(hand("commands/v1", "view", { plugin: HAND, command: "own" }), { code: "not-ready" }, `own view from ${window}`);
  }

  assert.deepEqual(await app("commands/v1", "action", { plugin: NOTES, command: "find", viewId: opened.viewId, action: "go" }), { message: "private answer" });
  assert.deepEqual(await app("commands/v1", "closeView", { viewId: opened.viewId }), { closed: true });
});

test("a view that lives in another host cannot be reached under a different plugin's name", async () => {
  const { host } = await openHost();
  const forwarded = [];
  host.commands.remoteView = (kind, plugin) => {
    forwarded.push([kind, plugin]);
    return Promise.resolve(kind === "command.closeView" ? { closed: true } : { viewId: "view-remote", view: { type: "detail", markdown: "x" } });
  };
  const app = from(host, "main");
  const hand = from(host, PEER_WINDOW, HAND);
  await app("commands/v1", "view", { plugin: "@far/away", command: "find" });
  forwarded.length = 0;

  await assert.rejects(hand("commands/v1", "view", { plugin: HAND, command: "own", viewId: "view-remote" }), { code: "not-found" });
  await assert.rejects(hand("commands/v1", "action", { plugin: HAND, command: "own", viewId: "view-remote", action: "go" }), { code: "not-found" });
  assert.deepEqual(await hand("commands/v1", "closeView", { viewId: "view-remote" }), { closed: false });
  assert.deepEqual(forwarded, []);

  assert.deepEqual(await app("commands/v1", "closeView", { viewId: "view-remote" }), { closed: true });
  assert.deepEqual(forwarded, [["command.closeView", "@far/away"]]);
});

test("a plugin closes the views it opened and its own command's views, never one that somebody else opened", async () => {
  const { host } = await openHost();
  const app = from(host, "main");
  const market = from(host, "worker", MARKET);
  const notes = from(host, "worker", NOTES);
  const find = { plugin: NOTES, command: "find" };
  const byApp = (await app("commands/v1", "view", find)).viewId;
  const byMarket = (await market("commands/v1", "view", find)).viewId;
  await app("commands/v1", "view", { ...find, viewId: byMarket, query: "refreshed" });

  assert.deepEqual(await market("commands/v1", "closeView", { viewId: byApp }), { closed: false });
  assert.deepEqual(await market("commands/v1", "closeView", { viewId: byMarket }), { closed: true });
  assert.deepEqual(await notes("commands/v1", "closeView", { viewId: byApp }), { closed: true });

  const forwarded = [];
  host.commands.remoteView = (kind) => {
    forwarded.push(kind);
    return Promise.resolve(kind === "command.closeView" ? { closed: true } : { viewId: `view-far-${forwarded.length}`, view: { type: "detail", markdown: "x" } });
  };
  const far = { plugin: "@far/away", command: "find" };
  const farByApp = (await app("commands/v1", "view", far)).viewId;
  const farByMarket = (await market("commands/v1", "view", far)).viewId;
  forwarded.length = 0;
  assert.deepEqual(await market("commands/v1", "closeView", { viewId: farByApp }), { closed: false });
  assert.deepEqual(forwarded, []);
  assert.deepEqual(await market("commands/v1", "closeView", { viewId: farByMarket }), { closed: true });
  assert.deepEqual(forwarded, ["command.closeView"]);
});

test("intents/v1 dispatch follows the same rule as run", async () => {
  const { host } = await openHost();
  const payload = { type: "text/plain", text: "hi" };
  for (const window of [PEER_WINDOW, "main"]) {
    const hand = from(host, window, HAND);
    await assert.rejects(hand("intents/v1", "dispatch", { plugin: NOTES, command: "save", payload }), { code: "forbidden" });
    await assert.rejects(hand("intents/v1", "dispatch", { plugin: NOTES, command: "find", payload }), { code: "forbidden" });
    assert.equal((await hand("intents/v1", "dispatch", { plugin: HAND, command: "own", payload })).open.plugin, HAND);
  }
  assert.deepEqual((await from(host, "main")("intents/v1", "dispatch", { plugin: NOTES, command: "save", payload })).output, { saved: "hi" });
});

test("market plugins and Fuyu's own windows still drive other plugins' commands", async () => {
  const { host } = await openHost();
  for (const call of [from(host, "worker", MARKET), from(host, "main", MARKET), from(host, "main")]) {
    const opened = await call("commands/v1", "view", { plugin: NOTES, command: "find", query: "q" });
    assert.equal(opened.view.markdown, "private q");
    assert.deepEqual(await call("commands/v1", "action", { plugin: NOTES, command: "find", viewId: opened.viewId, action: "go" }), { message: "private answer" });
    assert.deepEqual(await call("commands/v1", "closeView", { viewId: opened.viewId }), { closed: true });
    assert.deepEqual(await call("commands/v1", "run", { plugin: NOTES, command: "save" }), { saved: null });
    assert.deepEqual((await call("intents/v1", "dispatch", { plugin: NOTES, command: "save", payload: { type: "text/plain", text: "hi" } })).output, { saved: "hi" });
  }
});

test("a hand-installed plugin cannot listen to other plugins' view updates", async () => {
  const { host } = await openHost();
  const on = (event, window, plugin) => host.serviceHub.windowCall("service.on", { service: "commands/v1", event }, window, plugin);
  assert.throws(() => on("viewUpdated", PEER_WINDOW, HAND), { code: "forbidden" });
  assert.throws(() => on("viewUpdated", "main", HAND), { code: "forbidden" });
  assert.equal(on("changed", PEER_WINDOW, HAND), true);
  assert.equal(on("viewUpdated", "worker", MARKET), true);
  assert.equal(on("viewUpdated", "main"), true);
});

test("the single-process host holds a hand-installed plugin to the same service limits", async () => {
  const space = workspace({
    "packages/@ann/hand/package.json": manifest("@ann/hand", {
      permissions: ["system:read", "system:audio", "system:power", "system:radio"],
    }),
    "packages/@ann/hand/icon.png": "",
    "packages/@ann/hand/host.mjs": `import { commandsV1, defineService } from "@fuyu/plugin-base/services";
const sysV1 = defineService("system-control/v1", {
  methods: { levels: {}, setVolume: {}, power: {}, setRadio: {} },
  events: { changed: true },
});
export function apply(ctx) {
  globalThis.runHandSysProbe = async () => {
    const codes = {};
    for (const event of ["viewUpdated", "changed"]) {
      try {
        ctx.services.get(commandsV1).on(event, () => {});
        codes[event] = "allowed";
      } catch (error) {
        codes[event] = error.code;
      }
    }
    const sys = ctx.services.get(sysV1);
    for (const [key, call] of [["levels", () => sys.levels()], ["setVolume", () => sys.setVolume({ level: 0.5 })], ["power", () => sys.power({ action: "lock" })], ["setRadio", () => sys.setRadio({ wifi: true })]]) {
      codes[key] = await call().then(() => "allowed", (error) => error.code);
    }
    return codes;
  };
}
`,
    "plugins.yml": config([{ id: '"@ann/hand"', name: "./hand.mjs", extra: "  source: manual\n" }]),
  });
  cleanup.push(space.remove, () => delete globalThis.runHandSysProbe);
  const host = await startHost({ dir: space.dir, tier: "all", enableWorkerPool: false });
  cleanup.push(() => host.stop());
  await host.settle();
  const { defineService } = await import("@fuyu/plugin-base/services");
  host.serviceHub.provideBuiltin(
    host.ctx,
    defineService("system-control/v1", { methods: { levels: {}, setVolume: {}, power: {}, setRadio: {} }, events: { changed: true } }),
    { levels: () => ({ volume: 0.5 }), setVolume: () => ({ ok: true }), power: () => ({ ok: true }), setRadio: () => ({ ok: true }) },
  );
  assert.deepEqual(await globalThis.runHandSysProbe(), {
    viewUpdated: "forbidden",
    changed: "allowed",
    levels: "allowed",
    setVolume: "forbidden",
    power: "forbidden",
    setRadio: "forbidden",
  });
  await assert.rejects(from(host, "main", HAND)("system-control/v1", "setVolume", { level: 0.5 }), { code: "forbidden" });
  for (const service of RESTRICTED_BLOCKED_SERVICE_SET) {
    assert.throws(() => host.serviceHub.allowed({ plugin: HAND, window: "main" }, service), { message: new RegExp(service.replaceAll(".", "\\.")) }, service);
  }
});

test("window rules are changed by Fuyu's own windows only, and a plugin only sees its own windows and rules", async () => {
  const { host, dir } = await openHost();
  const app = from(host, "settings");
  const heardByRoot = [];
  await host.ctx.plugin({
    name: "inspector",
    apply(ctx) {
      ctx.services.get(pluginWindowsV1).on("changed", (event) => heardByRoot.push(event));
    },
  });

  for (const window of ["worker", "main"]) {
    const market = from(host, window, MARKET);
    await assert.rejects(market("plugin-windows/v1", "setRules", { id: NOTES, hideAll: true }), { code: "forbidden" });
    await assert.rejects(market("plugin-windows/v1", "setRules", { id: MARKET, hideAll: false }), { code: "forbidden" });
    await assert.rejects(market("plugin-windows/v1", "getRules", { id: NOTES }), { code: "forbidden" });
    assert.equal((await market("plugin-windows/v1", "getRules", { id: MARKET })).hideAll, false);
    assert.deepEqual((await market("plugin-windows/v1", "list", {})).items.map((item) => item.pluginId), [MARKET]);
    assert.deepEqual((await market("plugin-windows/v1", "list", { id: NOTES })).items, []);
  }
  await assert.rejects(app("plugin-windows/v1", "setRules", { id: "__proto__", hideAll: true }), { code: "bad-params" });
  assert.equal(existsSync(join(dir, WINDOW_RULES_FILE)), false);

  assert.deepEqual((await app("plugin-windows/v1", "list", {})).items.map((item) => item.pluginId).sort(), [MARKET, NOTES]);
  await app("plugin-windows/v1", "setRules", { id: NOTES, hideAll: true });
  assert.equal((await app("plugin-windows/v1", "getRules", { id: NOTES })).hideAll, true);
  assert.equal(heardByRoot.at(-1).plugin, NOTES);
  assert.deepEqual(heardByRoot.at(-1).items.map((item) => item.pluginId), [NOTES]);
  assert.equal(heardByRoot.at(-1).rules.hideAll, true);
});

test("changes to one plugin's windows are published to that plugin and Fuyu's own windows only", async () => {
  const { host } = await openHost();
  const published = [];
  host.serviceHub.attachWindows({
    connected: () => ["settings", subscriberId("plugin-window", MARKET)],
    publish: (name, data, options) => published.push({ event: data.event, data: data.data, options }),
  });
  host.serviceHub.windowCall("service.on", { service: "plugin-windows/v1", event: "changed" }, "settings");
  host.serviceHub.windowCall("service.on", { service: "plugin-windows/v1", event: "changed" }, "plugin-window", MARKET);
  await from(host, "settings")("plugin-windows/v1", "setRules", { id: NOTES, hideAll: true });
  assert.ok(published.length > 0);
  for (const item of published) assert.deepEqual(item.options, { plugin: NOTES });
});

test("plugin code cannot listen to or raise the host's internal service events", async () => {
  const space = workspace({
    "packages/@ann/probe/package.json": manifest("@ann/probe", {}),
    "packages/@ann/probe/icon.png": "",
    "packages/@ann/probe/host.mjs": `import { commandsV1 } from "@fuyu/plugin-base/services";
export function apply(ctx) {
  const codes = {};
  for (const method of ["on", "once", "emit", "parallel", "serial", "bail"]) {
    try {
      const result = ctx[method]("service:commands/v1:changed", () => {});
      result?.catch?.(() => {});
      codes[method] = "allowed";
    } catch (error) {
      codes[method] = error.code;
    }
  }
  globalThis.serviceEventProbe = { codes, heard: 0 };
  ctx.services.get(commandsV1).on("changed", () => (globalThis.serviceEventProbe.heard += 1));
}
`,
    "plugins.yml": config([{ id: '"@ann/probe"', name: "./probe.mjs", extra: "  source: market\n" }]),
  });
  cleanup.push(space.remove, () => delete globalThis.serviceEventProbe);
  const host = await startHost({ dir: space.dir, tier: "main", enableWorkerPool: false });
  cleanup.push(() => host.stop());
  await host.settle();
  const { codes } = globalThis.serviceEventProbe;
  assert.deepEqual(codes, { on: "forbidden", once: "forbidden", emit: "forbidden", parallel: "forbidden", serial: "forbidden", bail: "forbidden" });
  await from(host, "settings")("commands/v1", "setKeybinding", { plugin: "@ann/probe", command: "go", keybinding: "Alt+G" });
  assert.ok(globalThis.serviceEventProbe.heard > 0, "ctx.services.get(...).on keeps working");
});

test("a service event is published with the plugins that asked for it", async () => {
  const { host } = await openHost();
  const published = [];
  host.serviceHub.attachWindows({
    connected: () => ["settings", subscriberId("main", MARKET), subscriberId(PEER_WINDOW, HAND)],
    publish: (name, data, options) => published.push(options),
  });
  host.serviceHub.windowCall("service.on", { service: "commands/v1", event: "changed" }, "settings");
  host.serviceHub.windowCall("service.on", { service: "commands/v1", event: "changed" }, PEER_WINDOW, HAND);
  await from(host, "settings")("commands/v1", "setKeybinding", { plugin: NOTES, command: "save", keybinding: "Alt+G" });
  assert.ok(published.length > 0);
  assert.deepEqual([...published.at(-1).subscribers].sort(), [subscriberId(PEER_WINDOW, HAND), "settings"].sort());
});

test("window connections, restricted hosts, plugin processes and workers only take service events their plugins asked for", async () => {
  const server = await openWindowSocket({ origins: ["tauri://localhost"], snapshot: () => ({}), onCall: () => true });
  cleanup.push(() => server.close());
  const connect = async (name, token, window) => {
    const heard = [];
    const socket = new WebSocket(`ws://127.0.0.1:${server.port}`, { origin: "tauri://localhost" });
    cleanup.push(() => socket.close());
    await once(socket, "open");
    const welcomed = new Promise((resolve) => {
      socket.on("message", (raw) => {
        const message = JSON.parse(String(raw));
        if (message.type === "welcome") resolve();
        if (message.type === "event") heard.push(message.data.event ?? message.data.locale);
      });
    });
    socket.send(JSON.stringify({ type: "hello", token, protocol: WINDOW_PROTOCOL, window }));
    await welcomed;
    return [name, heard];
  };
  const heard = Object.fromEntries([
    await connect("app", server.token, "main"),
    await connect("market", server.issuePluginToken(MARKET), "main"),
    await connect("marketElsewhere", server.issuePluginToken(MARKET), "side"),
    await connect("notes", server.issuePluginToken(NOTES), "main"),
    await connect("hand", server.issuePeerToken(HAND), PEER_WINDOW),
    await connect("quiet", server.issuePeerToken("@ann/quiet"), PEER_WINDOW),
  ]);
  const subscribers = new Set([subscriberId("main", MARKET), subscriberId(PEER_WINDOW, HAND), subscriberId("process", "@far/a"), subscriberId("worker", "@pool/a")]);
  const message = { service: "ann.echo/v1", event: "said", data: null };
  server.publish("service", message, { subscribers });
  server.publish("locale", { locale: "en" });
  await eventually(() => Object.values(heard).every((list) => list.includes("en")), "every connection to hear the locale");
  assert.deepEqual(heard, { app: ["said", "en"], market: ["said", "en"], marketElsewhere: ["en"], notes: ["en"], hand: ["said", "en"], quiet: ["en"] });

  const pushed = [];
  const peer = new PeerHub();
  peer.pushRpc = ({ plugin }) => pushed.push(plugin);
  peer.rpcConnected = new Set([HAND, "@ann/quiet"]);
  peer.forwardWindowPublish("service", message, { subscribers });
  assert.deepEqual(pushed.splice(0), [HAND]);

  const isolated = new IsolatedProcessHub();
  isolated.pushToPlugin = (plugin) => pushed.push(plugin);
  isolated.rpcConnected = new Set(["@far/a", "@far/b"]);
  isolated.forwardWindowPublish("service", message, { subscribers });
  assert.deepEqual(pushed.splice(0), ["@far/a"]);

  const pool = new WorkerPoolHub({ dir: "." });
  pool.slots = new Map([
    [1, { assigned: new Set(["@pool/a", "@pool/b"]), notify: () => pushed.push("first") }],
    [2, { assigned: new Set(["@pool/c"]), notify: () => pushed.push("second") }],
  ]);
  pool.forwardWindowPublish("service", message, { subscribers });
  assert.deepEqual(pushed, ["first"]);
});
