import assert from "node:assert/strict";
import { spawn } from "node:child_process";
import { once } from "node:events";
import { createInterface } from "node:readline";
import { fileURLToPath } from "node:url";
import { after, test } from "node:test";
import WebSocket from "ws";
import { WINDOW_PROTOCOL } from "@fuyu/plugin-base/protocol";
import { TIER, restrictedEntry, withTier } from "../src/host/peer.mjs";
import { config, sleep, workspace } from "./workspace.mjs";

const MAIN = fileURLToPath(new URL("../src/host/main.mjs", import.meta.url));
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
const echoV1 = defineService("ann.echo/v1", { methods: { echo: true, pulse: true, interest: true }, events: { pulsed: true } });
export function apply(ctx) {
  let latestInterest = [];
  const handle = ctx.services.provide(echoV1, {
    echo: ({ text }, caller) => ({ text, plugin: caller.plugin ?? null }),
    pulse: ({ value }) => ({ emitted: handle.emit("pulsed", { value }) }),
    interest: () => ({ events: latestInterest }),
  });
  handle.onInterest((events) => {
    latestInterest = events;
  });
}
`;

const HAND = `import { defineService } from "@fuyu/plugin-base/services";
const echoV1 = defineService("ann.echo/v1", { methods: { echo: true, pulse: true, interest: true }, events: { pulsed: true } });
export const inject = ["clients", "secrets"];
export function apply(ctx) {
  let secrets = null;
  try {
    void ctx.secrets;
  } catch (error) {
    secrets = error.code;
  }
  const heard = [];
  const echo = ctx.services.get(echoV1);
  echo.on("pulsed", (event) => heard.push(event.value));
  ctx.clients.handle("report", async () => ({ echoed: await echo.echo({ text: "hi" }), secrets, heard }));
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

function launch(dir, args) {
  const child = spawn(process.execPath, ["--disallow-code-generation-from-strings", MAIN, "--dir", dir, ...args], { stdio: ["pipe", "pipe", "pipe"] });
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
  assert.deepEqual(report, { echoed: { text: "hi", plugin: "@ann/hand" }, secrets: "restricted", heard: [] });
  await eventually(
    async () => (await call("service.call", { service: "ann.echo/v1", method: "interest", params: {} }))?.events?.includes("pulsed"),
    "the main host provider to hear the restricted plugin's event subscription",
  );
  await call("service.call", { service: "ann.echo/v1", method: "pulse", params: { value: "first" } });
  await call("service.call", { service: "ann.echo/v1", method: "pulse", params: { value: "second" } });
  await eventually(
    async () => (await call("plugin.call", { plugin: "@ann/hand", method: "report" })).heard.length === 2,
    "the restricted plugin to receive multiple live service events without being dropped",
  );
  assert.deepEqual((await call("plugin.call", { plugin: "@ann/hand", method: "report" })).heard, ["first", "second"]);

  restricted.child.kill("SIGKILL");
  await once(restricted.child, "exit");
  await eventually(async () => (await handOf())?.state === "loading", "the main host to notice the restricted host is gone");
  assert.deepEqual(
    (await call("service.call", { service: "ann.echo/v1", method: "interest", params: {} })).events,
    [],
    "the restricted host's event interest is dropped when it disconnects",
  );
  assert.equal((await handOf()).tier, "restricted");
  await assert.rejects(call("plugin.call", { plugin: "@ann/hand", method: "report" }), (error) => error.code === "not-ready");

  await startRestricted();
  assert.equal((await call("plugin.call", { plugin: "@ann/hand", method: "report" })).echoed.text, "hi");
});
