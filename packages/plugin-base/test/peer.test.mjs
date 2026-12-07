import assert from "node:assert/strict";
import { spawn } from "node:child_process";
import { once } from "node:events";
import { mkdirSync, realpathSync, symlinkSync } from "node:fs";
import { dirname, join } from "node:path";
import { createInterface } from "node:readline";
import { fileURLToPath } from "node:url";
import { after, test } from "node:test";
import WebSocket from "ws";
import { WINDOW_PROTOCOL } from "@fuyu/plugin-base/protocol";
import { PeerLink, TIER, restrictedEntry, withTier } from "../src/host/peer.mjs";
import { startHost } from "../src/host/kernel.mjs";
import { openWindowSocket } from "../src/host/sockets.mjs";
import { config, sleep, workspace } from "./workspace.mjs";

const MAIN = fileURLToPath(new URL("../src/host/main.mjs", import.meta.url));
const REPO_ROOT = fileURLToPath(new URL("../../..", import.meta.url));
const HOST_ROOT = realpathSync(REPO_ROOT);
const cleanup = [];
after(async () => {
  for (const step of cleanup.reverse()) await step();
});

const manifest = (name, app) =>
  JSON.stringify({
    name,
    version: "1.0.0",
    type: "module",
    license: "MIT",
    repository: "github:ann/plugins",
    engines: { fuyu: ">=0.5.0" },
    fuyu: { manifest: 1, displayName: { "zh-CN": name, en: name }, description: { "zh-CN": "测试", en: "Test" }, icon: "icon.png", categories: ["utilities"], host: "host.mjs", ...app },
  });

const ECHO = `import { defineService } from "@fuyu/plugin-base/services";
const echoV1 = defineService("ann.echo/v1", { methods: { echo: true }, events: {} });
export function apply(ctx) {
  ctx.services.provide(echoV1, { echo: ({ text }, caller) => ({ text, plugin: caller.plugin ?? null }) });
}
`;

const HAND = `import { defineService } from "@fuyu/plugin-base/services";
const echoV1 = defineService("ann.echo/v1", { methods: { echo: true }, events: {} });
export const inject = ["clients", "secrets"];
export function apply(ctx) {
  let secrets = null;
  try {
    void ctx.secrets;
  } catch (error) {
    secrets = error.code;
  }
  ctx.clients.handle("report", async () => ({ echoed: await ctx.services.get(echoV1).echo({ text: "hi" }), secrets }));
}
`;

const FILES = {
  "echo/package.json": manifest("@ann/echo", { provides: ["ann.echo/v1"] }),
  "echo/host.mjs": ECHO,
  "packages/@ann/hand/package.json": manifest("@ann/hand", { client: { settings: "host.mjs" } }),
  "packages/@ann/hand/host.mjs": HAND,
  "plugins.yml": config([
    { id: '"@ann/echo"', name: "./echo/host.mjs", extra: "  source: dev\n  path: ./echo\n" },
    { id: '"@ann/hand"', name: "./hand.mjs", extra: "  source: manual\n" },
  ]),
};

const NODE_ENV_NOT_INHERITED = ["NODE_OPTIONS", "NODE_PATH", "NODE_CHANNEL_FD", "NODE_CHANNEL_SERIALIZATION_MODE", "NODE_UNIQUE_ID", "NODE_V8_COVERAGE", "NODE_PRESERVE_SYMLINKS"];

function hostEnv() {
  const env = { ...process.env };
  for (const name of NODE_ENV_NOT_INHERITED) delete env[name];
  return env;
}

function launch(dir, args, nodeArgs = []) {
  const child = spawn(process.execPath, ["--disallow-code-generation-from-strings", ...nodeArgs, MAIN, "--dir", dir, ...args], { stdio: ["pipe", "pipe", "pipe"], env: hostEnv() });
  cleanup.push(() => child.kill("SIGKILL"));
  const messages = [];
  const waiters = [];
  createInterface({ input: child.stdout }).on("line", (line) => {
    const message = JSON.parse(line);
    messages.push(message);
    for (const waiter of [...waiters]) if (waiter.match(message)) waiters.splice(waiters.indexOf(waiter), 1) && waiter.resolve(message);
  });
  let stderr = "";
  child.stderr.on("data", (chunk) => (stderr += chunk));
  const next = (match, ms = 15000) =>
    new Promise((resolve, reject) => {
      const found = messages.find(match);
      if (found) return resolve(found);
      const timer = setTimeout(() => reject(new Error(`no matching message in ${ms} ms; stderr: ${stderr}`)), ms);
      waiters.push({ match, resolve: (message) => (clearTimeout(timer), resolve(message)) });
    });
  let id = 100;
  const call = async (method, params) => {
    const asked = ++id;
    child.stdin.write(`${JSON.stringify({ jsonrpc: "2.0", id: asked, method, params })}\n`);
    const answer = await next((message) => message.id === asked && !message.method);
    if (answer.error) throw new Error(answer.error.message);
    return answer.result;
  };
  return { child, next, call };
}

async function eventually(check, label, ms = 10000) {
  const deadline = Date.now() + ms;
  while (Date.now() < deadline) {
    if (await check()) return;
    await sleep(25);
  }
  assert.fail(`timed out waiting for ${label}`);
}

async function window(port, token) {
  const socket = new WebSocket(`ws://127.0.0.1:${port}`, { origin: "tauri://localhost" });
  cleanup.push(() => socket.close());
  await once(socket, "open");
  const pending = new Map();
  let next = 0;
  const welcomed = new Promise((resolve) => {
    socket.on("message", (data) => {
      const message = JSON.parse(String(data));
      if (message.type === "welcome") resolve();
      if (message.type === "result") pending.get(message.id)?.(message);
    });
  });
  socket.send(JSON.stringify({ type: "hello", token, protocol: WINDOW_PROTOCOL, window: "settings" }));
  await welcomed;
  return (method, params) =>
    new Promise((resolve, reject) => {
      const asked = ++next;
      pending.set(asked, (message) => (message.error ? reject(Object.assign(new Error(message.error.message), { code: message.error.code })) : resolve(message.result)));
      socket.send(JSON.stringify({ type: "call", id: asked, method, params }));
    });
}

test("only plugins installed by hand and not trusted go to the restricted host", () => {
  assert.equal(restrictedEntry({ id: "a", source: "manual" }), true);
  assert.equal(restrictedEntry({ id: "a", source: "manual", trusted: true }), false);
  assert.equal(restrictedEntry({ id: "a", source: "market" }), false);
  const entries = [{ id: "m", source: "manual" }, { id: "k", source: "market" }, { id: "t", source: "manual", trusted: true }];
  assert.deepEqual(withTier(entries, "all"), entries);
  assert.deepEqual(withTier(entries, "restricted").map((entry) => entry.id), ["m"]);
  assert.deepEqual(withTier(entries, "main").map((entry) => [entry.id, entry[TIER] ?? null]), [["m", "restricted"], ["k", null], ["t", null]]);
});

test("a plugin installed by hand runs in the restricted host, reaches services and windows through the main host, and comes back after the restricted host is killed", async () => {
  const space = workspace(FILES);
  cleanup.push(space.remove);
  const main = launch(space.dir, ["--tier", "main"]);
  const ready = await main.next((message) => message.method === "ready");
  assert.equal(ready.params.tier, "main");
  assert.deepEqual(ready.params.restricted, ["@ann/hand"], "the main host tells Rust which plugins need the restricted host");
  const call = await window(ready.params.windows.port, ready.params.windows.token);
  const handOf = async () => (await call("status")).find((plugin) => plugin.id === "@ann/hand");
  assert.equal((await handOf()).tier, "restricted");
  assert.equal((await call("status")).find((plugin) => plugin.id === "@ann/echo").state, "running");

  const startRestricted = async () => {
    const peer = await main.call("peer.issue");
    const restricted = launch(space.dir, ["--tier", "restricted", "--peer-port", String(peer.port), "--peer-token", peer.token]);
    const up = await restricted.next((message) => message.method === "ready");
    assert.equal(up.params.tier, "restricted");
    assert.deepEqual(up.params.plugins.map((plugin) => plugin.id), ["@ann/hand"], "the restricted host loads only the plugin installed by hand");
    await eventually(async () => (await handOf())?.state === "running", "the plugin to run in the restricted host");
    return restricted;
  };

  const restricted = await startRestricted();
  const report = await call("plugin.call", { plugin: "@ann/hand", method: "report" });
  assert.deepEqual(report, { echoed: { text: "hi", plugin: "@ann/hand" }, secrets: "restricted" });

  restricted.child.kill("SIGKILL");
  await once(restricted.child, "exit");
  await eventually(async () => (await handOf())?.state === "loading", "the main host to notice the restricted host is gone");
  assert.equal((await handOf()).tier, "restricted");
  await assert.rejects(call("plugin.call", { plugin: "@ann/hand", method: "report" }), (error) => error.code === "not-ready");

  await startRestricted();
  assert.equal((await call("plugin.call", { plugin: "@ann/hand", method: "report" })).echoed.text, "hi");
});

function restrictedNodeArgs(dir, ids) {
  const major = Number(process.versions.node.split(".")[0]);
  const flags = [
    "--permission",
    `--allow-fs-read=${HOST_ROOT}`,
    ...(REPO_ROOT === HOST_ROOT ? [] : [`--allow-fs-read=${REPO_ROOT}`]),
    `--allow-fs-read=${join(dir, "plugins.yml")}`,
  ];
  for (const id of ids) {
    const pkg = join(dir, "packages", ...id.split("/"));
    const data = join(dir, "data", ...id.split("/"));
    flags.push(`--allow-fs-read=${pkg}`, `--allow-fs-read=${data}`, `--allow-fs-write=${data}`);
  }
  for (let current = dir; ; ) {
    flags.push(`--allow-fs-read=${join(current, "package.json")}`);
    const parent = dirname(current);
    if (parent === current) break;
    current = parent;
  }
  if (major >= 25) flags.push("--allow-net");
  return flags;
}

test("startHost in a --permission subprocess tolerates an unpermitted root realpath", async () => {
  const space = workspace({
    "real/packages/@ann/hand/package.json": manifest("@ann/hand", { client: { settings: "host.mjs" } }),
    "real/packages/@ann/hand/host.mjs": "export function apply() {}\n",
    "real/plugins.yml": config([{ id: '"@ann/hand"', name: "./hand.mjs", extra: "  source: manual\n" }]),
  });
  cleanup.push(space.remove);
  const baseDir = realpathSync(space.dir);
  const canonDir = join(baseDir, "real");
  const linkDir = join(baseDir, "linked");
  mkdirSync(join(canonDir, "data", "@ann", "hand"), { recursive: true });
  symlinkSync(canonDir, linkDir, "junction");
  const kernelUrl = new URL("../src/host/kernel.mjs", import.meta.url).href;
  const script = [
    'import assert from "node:assert/strict";',
    `const { startHost } = await import(${JSON.stringify(kernelUrl)});`,
    `const linked = await startHost({ dir: ${JSON.stringify(linkDir)}, tier: "restricted" }); await linked.settle(); await linked.stop();`,
    `const host = await startHost({ dir: ${JSON.stringify(canonDir)}, tier: "restricted" }); await host.settle();`,
    'assert.equal(host.status().find((p) => p.id === "@ann/hand")?.state, "running");',
    'assert.deepEqual(host.clients().map((c) => c.path), ["packages/@ann/hand/host.mjs"]); await host.stop();',
  ].join(" ");
  const child = spawn(process.execPath, ["--disallow-code-generation-from-strings", ...restrictedNodeArgs(canonDir, ["@ann/hand"]), "--input-type=module", "-e", script], { stdio: ["ignore", "pipe", "pipe"], env: hostEnv() });
  let stderr = "";
  child.stderr.on("data", (chunk) => (stderr += chunk));
  const [code] = await once(child, "exit");
  assert.equal(code, 0, stderr);
});

test("PeerLink handles early service events and peer requests before its host is attached", async () => {
  const calls = [];
  const link = new PeerLink({ port: 1, token: "token" });
  link.socket = {
    readyState: 1,
    send(raw) {
      const message = JSON.parse(raw);
      calls.push(message);
      if (message.type === "call") link.settle({ id: message.id, result: true });
    },
    close() {},
  };
  assert.doesNotThrow(() => link.event("service", { service: "ann.echo/v1", event: "said", data: { text: "early" } }));
  await link.answer({ id: "p1", kind: "access", plugin: "@ann/hand" });
  assert.equal(calls.length, 1);
  assert.equal(calls[0].method, "peer.result");
  assert.equal(calls[0].params.id, "p1");
  assert.equal(calls[0].params.error?.code, "not-ready");
  assert.equal(await link.report(), null);
});

const STREAMING_ECHO = `import { defineService } from "@fuyu/plugin-base/services";
const echoV1 = defineService("ann.echo/v1", { methods: { say: true, listening: true }, events: { said: true, tick: true } });
export function apply(ctx) {
  let events = [];
  const handle = ctx.services.provide(echoV1, {
    say: ({ text }) => {
      handle.emit("said", { text });
      return { ok: true };
    },
    listening: () => events,
  });
  handle.onInterest((next) => {
    events = next;
  });
  ctx.setInterval(() => handle.emit("tick", { at: Date.now() }), 5);
}
`;

const LISTENING_HAND = `import { defineService } from "@fuyu/plugin-base/services";
const echoV1 = defineService("ann.echo/v1", { methods: { say: true, listening: true }, events: { said: true, tick: true } });
export const inject = ["clients"];
export async function apply(ctx) {
  await new Promise((resolve) => setTimeout(resolve, 30));
  const heard = [];
  ctx.services.get(echoV1).on("said", (data) => heard.push(data.text));
  ctx.clients.handle("heard", () => heard);
}
`;

test("service events from the main host reach a restricted plugin when no UI window is connected", async () => {
  const space = workspace({
    "echo/package.json": manifest("@ann/echo", { provides: ["ann.echo/v1"] }),
    "echo/host.mjs": STREAMING_ECHO,
    "packages/@ann/hand/package.json": manifest("@ann/hand", {}),
    "packages/@ann/hand/host.mjs": LISTENING_HAND,
    "plugins.yml": config([
      { id: '"@ann/echo"', name: "./echo/host.mjs", extra: "  source: dev\n  path: ./echo\n" },
      { id: '"@ann/hand"', name: "./hand.mjs", extra: "  source: manual\n" },
    ]),
  });
  cleanup.push(space.remove);
  const mainHost = await startHost({ dir: space.dir, tier: "main" });
  cleanup.push(() => mainHost.stop());
  await mainHost.settle();

  let peerAlive = true;
  const link = new PeerLink({ port: 1, token: "token" });
  const fakeWindows = { peerConnected: () => peerAlive, publish: (name, data) => link.event(name, data) };
  mainHost.peer.attach(fakeWindows, mainHost.restrictedIds);
  mainHost.serviceHub.attachWindows({ connected: () => [], peerConnected: () => fakeWindows.peerConnected(), publish: (name, data) => fakeWindows.publish(name, data) });
  link.socket = {
    readyState: 1,
    send(raw) {
      const message = JSON.parse(raw);
      if (message.type !== "call") return;
      Promise.resolve(mainHost.peer.call(message.method, message.params, mainHost.serviceHub)).then(
        (result) => link.settle({ id: message.id, result: result ?? null }),
        (error) => link.settle({ id: message.id, error: { code: error?.code ?? "failed", message: String(error?.message ?? error) } }),
      );
    },
    close() {},
  };

  const restrictedHost = await startHost({ dir: space.dir, tier: "restricted", remote: link });
  cleanup.push(() => restrictedHost.stop());
  link.host = restrictedHost;
  await restrictedHost.settle();
  await eventually(() => mainHost.serviceHub.interest.size === 1, "the main host to record the peer event subscription");

  await mainHost.serviceHub.windowCall("service.call", { service: "ann.echo/v1", method: "say", params: { text: "first" } }, "settings");
  await mainHost.serviceHub.windowCall("service.call", { service: "ann.echo/v1", method: "say", params: { text: "second" } }, "settings");
  assert.deepEqual(await restrictedHost.ctx.clients.call("@ann/hand", "heard", null, "settings"), ["first", "second"]);

  peerAlive = false;
  await mainHost.serviceHub.windowCall("service.call", { service: "ann.echo/v1", method: "say", params: { text: "dropped" } }, "settings");
  assert.equal(mainHost.serviceHub.interest.size, 0);
  assert.deepEqual(await restrictedHost.ctx.clients.call("@ann/hand", "heard", null, "settings"), ["first", "second"]);
});

test("PeerLink over WebSocket keeps peer out of sockets.windows(), ignores superseded peer close, and answers early requests with not-ready", async () => {
  const results = [];
  let peerCloses = 0;
  const server = await openWindowSocket({
    origins: ["tauri://localhost"],
    snapshot: () => ({ plugins: [] }),
    onPeerClose: () => (peerCloses += 1),
    onCall: (method, params, _win, _plugin, peer) => (peer && method === "peer.result" && results.push(params), true),
  });
  cleanup.push(() => server.close());
  await window(server.port, server.token);
  const link = new PeerLink({ port: server.port, token: server.issuePeerToken() });
  cleanup.push(() => link.close());
  await link.open();
  assert.deepEqual(server.windows(), ["settings"]);
  assert.equal(server.peerConnected(), true);
  server.publish("service", { service: "ann.echo/v1", event: "said", data: { text: "early" } });
  server.publish("peer.request", { id: "p1", kind: "access", plugin: "@ann/hand" }, { peer: true });
  await eventually(() => results.length === 1, "the early peer.request reply");
  assert.equal(results[0].id, "p1");
  assert.equal(results[0].error?.code, "not-ready");

  const nextLink = new PeerLink({ port: server.port, token: server.issuePeerToken() });
  cleanup.push(() => nextLink.close());
  await Promise.all([nextLink.open(), once(link.socket, "close")]);
  assert.equal(peerCloses, 0);
  nextLink.close();
  await eventually(() => peerCloses === 1, "onPeerClose when the active peer closes");
});

test("under --permission without read access to --dir, the restricted host starts, survives startup broadcasts, and receives service events", async () => {
  const space = workspace({
    "echo/package.json": manifest("@ann/echo", { provides: ["ann.echo/v1"] }),
    "echo/host.mjs": STREAMING_ECHO,
    "packages/@ann/hand/package.json": manifest("@ann/hand", { client: { settings: "host.mjs" } }),
    "packages/@ann/hand/host.mjs": LISTENING_HAND,
    "plugins.yml": config([
      { id: '"@ann/echo"', name: "./echo/host.mjs", extra: "  source: dev\n  path: ./echo\n" },
      { id: '"@ann/hand"', name: "./hand.mjs", extra: "  source: manual\n" },
    ]),
  });
  cleanup.push(space.remove);
  const canonDir = realpathSync(space.dir);
  mkdirSync(join(canonDir, "data", "@ann", "hand"), { recursive: true });

  const main = launch(canonDir, ["--tier", "main"]);
  const ready = await main.next((message) => message.method === "ready");
  const call = await window(ready.params.windows.port, ready.params.windows.token);
  await call("service.on", { service: "ann.echo/v1", event: "tick" });

  const peer = await main.call("peer.issue");
  const restricted = launch(canonDir, ["--tier", "restricted", "--peer-port", String(peer.port), "--peer-token", peer.token], restrictedNodeArgs(canonDir, ["@ann/hand"]));
  const up = await restricted.next((message) => message.method === "ready" || message.method === "fatal");
  assert.equal(up.method, "ready", JSON.stringify(up));

  const handOf = async () => (await call("status")).find((plugin) => plugin.id === "@ann/hand");
  await eventually(async () => (await handOf())?.state === "running", "the restricted plugin to reach running state");
  await eventually(async () => (await call("service.call", { service: "ann.echo/v1", method: "listening" })).includes("said"), "the main host to register the peer event listener");
  assert.equal((await call("access", { plugin: "@ann/hand" })).plugin, "@ann/hand");

  await call("service.call", { service: "ann.echo/v1", method: "say", params: { text: "first" } });
  await call("service.call", { service: "ann.echo/v1", method: "say", params: { text: "second" } });
  await eventually(async () => (await call("plugin.call", { plugin: "@ann/hand", method: "heard" }))?.length === 2, "the restricted plugin to receive both service events");
  assert.deepEqual(await call("plugin.call", { plugin: "@ann/hand", method: "heard" }), ["first", "second"]);
});
