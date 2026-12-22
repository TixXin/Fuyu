import assert from "node:assert/strict";
import { spawn } from "node:child_process";
import { join } from "node:path";
import { createInterface } from "node:readline";
import { after, test } from "node:test";
import { fileURLToPath } from "node:url";
import WebSocket from "ws";
import { connectHost } from "@fuyu/plugin-base/client";
import { openWindowSocket } from "@fuyu/plugin-base/host";
import { CLOSE, WINDOW_PROTOCOL } from "@fuyu/plugin-base/protocol";
import { assertCaller } from "../../../src/desktop/ui/features/actions/host/callers.mjs";
import { pluginWindowView } from "../src/host/plugin-window-calls.mjs";
import { sleep, until, workspace } from "./workspace.mjs";

const MAIN = fileURLToPath(new URL("../src/host/main.mjs", import.meta.url));
const ORIGIN = "tauri://localhost";
const open = (url) => new WebSocket(url, { origin: ORIGIN });
const cleanup = [];
after(async () => {
  for (const step of cleanup.reverse()) await step();
});

const painter = (name) => `import { defineService } from "@fuyu/plugin-base/services";
export const name = "${name}";
export const inject = ["clients"];
const whoami = defineService("${name}-whoami/v1", { methods: { ask: true } });
export function apply(ctx) {
  ctx.clients.add("plugin-window", new URL("./window.js", import.meta.url).href);
  ctx.clients.add("island", new URL("./window.js", import.meta.url).href);
  ctx.clients.handle("hello", (params, { window }) => ({ from: "${name}", window }));
  ctx.services.provide(whoami, { ask: (params, caller) => ({ window: caller?.window ?? null, plugin: caller?.plugin ?? null }) });
}
`;

async function startMain() {
  const ids = ["painter", "other"];
  const space = workspace({
    "plugins.yml": "[]\n",
    "builtins/builtins.json": JSON.stringify({ format: 1, plugins: ids.map((id) => ({ id, kind: "builtin", root: id, host: "host.mjs", provides: [`${id}-whoami/v1`] })) }),
    ...Object.fromEntries(ids.flatMap((id) => [[`builtins/${id}/host.mjs`, painter(id)], [`builtins/${id}/window.js`, "export const name = 'w';\nexport function apply() {}\n"]])),
  });
  cleanup.push(space.remove);
  const child = spawn(process.execPath, [MAIN, "--dir", space.dir, "--builtins", join(space.dir, "builtins")], { stdio: ["pipe", "pipe", "inherit"] });
  const gone = new Promise((resolve) => child.once("close", resolve));
  cleanup.push(async () => {
    child.kill();
    await gone;
  });
  const answers = new Map();
  let ready;
  let fail;
  const started = new Promise((resolve, reject) => {
    ready = resolve;
    fail = reject;
    child.once("close", (code) => reject(new Error(`the host exited early (${code})`)));
  });
  createInterface({ input: child.stdout }).on("line", (line) => {
    const message = JSON.parse(line);
    if (message.method === "ready") ready(message.params);
    if (message.method === "fatal") fail(new Error(message.params.message));
    if (message.id !== undefined && !message.method) answers.get(message.id)?.(message);
  });
  let next = 0;
  const call = (method, params) =>
    new Promise((resolve) => {
      const id = ++next;
      answers.set(id, resolve);
      child.stdin.write(`${JSON.stringify({ jsonrpc: "2.0", id, method, params })}\n`);
    });
  return { info: await started, call };
}

async function connect(target, window) {
  let snapshot = null;
  const connection = connectHost({ resolve: async () => target, window, open, onSnapshot: (value) => (snapshot = value) });
  cleanup.push(() => connection.close());
  assert.ok(await until(() => snapshot !== null), "the window connects");
  return { connection, snapshot };
}

function closeCodeFor(port, hello) {
  const socket = open(`ws://127.0.0.1:${port}/`);
  socket.on("open", () => socket.send(JSON.stringify({ type: "hello", protocol: WINDOW_PROTOCOL, ...hello })));
  return new Promise((resolve) => {
    socket.on("message", () => {
      resolve("welcome");
      socket.close();
    });
    socket.on("close", resolve);
    socket.on("error", () => {});
  });
}

const refused = (code) => (error) => error?.code === code;

test("a plugin window is known to the host as its plugin and cannot pass for one of Fuyu's own windows", async () => {
  const { info, call } = await startMain();
  assert.deepEqual(info.plugins.map(({ id, state, error }) => [id, state, error]), [["painter", "running", undefined], ["other", "running", undefined]]);
  const issued = (await call("window.issue", { plugin: "painter", windowId: "main" })).result;
  assert.match(issued?.token ?? "", /^[0-9a-f]{64}$/);
  assert.equal(issued.port, info.windows.port);
  assert.notEqual(issued.token, info.windows.token);
  assert.equal((await call("window.issue", { plugin: "painter", windowId: "main" })).result.token, issued.token, "a reconnecting window keeps its token");
  assert.notEqual((await call("window.issue", { plugin: "painter", windowId: "second" })).result.token, issued.token);
  assert.ok((await call("window.issue", { plugin: "painter" })).error);

  assert.equal(await closeCodeFor(issued.port, { token: issued.token, window: "settings" }), CLOSE.badToken);
  assert.equal(await closeCodeFor(issued.port, { token: issued.token, window: "island" }), CLOSE.badToken);

  const { connection, snapshot } = await connect(issued, "plugin-window");
  assert.deepEqual(snapshot.clients.map(({ plugin, window }) => [plugin, window]), [["painter", "plugin-window"]]);
  assert.deepEqual(snapshot.plugins.map(({ id }) => id), ["painter"]);
  assert.equal(snapshot.host, null);
  assert.ok(!JSON.stringify(snapshot).includes(info.windows.token));

  const caller = await connection.call("service.call", { service: "painter-whoami/v1", method: "ask" });
  assert.deepEqual(caller, { window: "plugin-window", plugin: "painter" });
  assert.throws(() => assertCaller("setEnabled", caller), refused("forbidden"));
  await assert.rejects(connection.call("service.call", { service: "commands/v1", method: "setKeybinding", params: { plugin: "painter", command: "go", keybinding: null } }), refused("forbidden"));
  for (const method of ["status", "host", "access", "bisect", "devlog.read"]) await assert.rejects(connection.call(method, { plugin: "painter" }), refused("forbidden"), method);

  assert.deepEqual(await connection.call("plugin.call", { plugin: "painter", method: "hello" }), { from: "painter", window: "plugin-window" });
  await assert.rejects(connection.call("plugin.call", { plugin: "other", method: "hello" }), refused("forbidden"));
  assert.equal((await connection.call("client.wake", { plugin: "painter", window: "settings" })).window, "plugin-window");
  await assert.rejects(connection.call("client.wake", { plugin: "other" }), refused("forbidden"));
  await assert.rejects(connection.call("settings.setup", { plugin: "other", needed: true }), refused("forbidden"));

  const [entry] = snapshot.clients;
  assert.equal(await closeCodeFor(issued.port, { token: entry.token, window: "settings" }), CLOSE.badToken);
  const inner = await connect({ port: issued.port, token: entry.token }, "plugin-window");
  assert.deepEqual(inner.snapshot.clients, []);
  assert.deepEqual(await inner.connection.call("service.call", { service: "painter-whoami/v1", method: "ask" }), { window: "plugin-window", plugin: "painter" });

  const settings = await connect(info.windows, "settings");
  assert.deepEqual(await settings.connection.call("service.call", { service: "painter-whoami/v1", method: "ask" }), { window: "settings", plugin: null });
  assert.equal(settings.snapshot.clients.length, 4, "Fuyu's own windows still see every plugin");
});

test("a plugin window follows changes to its own plugin, and its token stops working once the window is gone", async () => {
  let version = "1";
  const server = await openWindowSocket({
    origins: [ORIGIN],
    windowTokenIdleMs: 40,
    snapshot: ({ shell, windowId, pushed }) => ({ version, shell, windowId, pushed }),
    onCall: () => null,
  });
  cleanup.push(() => server.close());
  const binding = { window: "plugin-window", windowId: "main", owner: "@ann/demo", shell: true };
  const token = server.issueWindowToken(binding);
  const entryToken = server.issueWindowToken({ ...binding, shell: false });
  assert.notEqual(entryToken, token);
  const seen = [];
  const connection = connectHost({ resolve: async () => ({ port: server.port, token }), window: "plugin-window", open, onSnapshot: (value) => seen.push(value) });
  assert.ok(await until(() => seen.length === 1));
  assert.deepEqual(seen[0], { version: "1", shell: true, windowId: "main", pushed: false });
  assert.deepEqual(server.windows(), [], "a plugin window does not count as one of Fuyu's own windows");
  version = "2";
  server.refreshShells();
  assert.ok(await until(() => seen.length === 2));
  assert.deepEqual(seen[1], { version: "2", shell: true, windowId: "main", pushed: true });

  assert.equal(server.revokePluginToken("@ann/demo"), true);
  assert.equal(await closeCodeFor(server.port, { token: entryToken, window: "plugin-window" }), CLOSE.badToken);
  await sleep(80);
  assert.equal(connection.state, "open", "stopping the plugin's interface leaves the window frame connected");

  connection.close();
  await sleep(120);
  assert.equal(await closeCodeFor(server.port, { token, window: "plugin-window" }), CLOSE.badToken);
});

test("a plugin window also gets the plugins that fill the slots its own plugin opened, and no others", () => {
  const point = (owner, surface) => ({ owner, surface });
  const entries = [
    { plugin: "@ann/board", window: "plugin-window" },
    { plugin: "@ben/card", window: "plugin-window", slots: ["ann.board/v1", "cat.shelf/v1"] },
    { plugin: "@cat/other", window: "plugin-window", slots: ["plugin-window.view/v1"] },
  ];
  const host = {
    slotPoints: () => ({ "ann.board/v1": point("@ann/board", "plugin-window"), "ann.strip/v1": point("@ann/board", "island"), "cat.shelf/v1": point("@cat/other", "plugin-window"), "cat.more/v1": point("@cat/other", "plugin-window") }),
    clients: () => entries,
    dormantSlots: () => [{ plugin: "@dan/asleep", slots: ["ann.board/v1"] }, { plugin: "@eve/asleep", slots: ["ann.strip/v1"] }],
  };
  const view = pluginWindowView(host, "@ann/board");
  assert.deepEqual(view.clients.map(({ plugin }) => plugin), ["@ann/board", "@ben/card"]);
  assert.deepEqual(view.dormantSlots.map(({ plugin }) => plugin), ["@dan/asleep"]);
  assert.deepEqual(Object.keys(view.slotPoints), ["ann.board/v1", "ann.strip/v1", "cat.shelf/v1"]);
  assert.deepEqual([...view.plugins], ["@ann/board", "@ben/card", "@dan/asleep"]);
});
