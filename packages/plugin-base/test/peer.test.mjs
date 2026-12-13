import assert from "node:assert/strict";
import { spawn } from "node:child_process";
import { once } from "node:events";
import { mkdirSync, realpathSync, symlinkSync } from "node:fs";
import { dirname, join, parse } from "node:path";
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

const HAND = `import { accountsV1, defineService, secretsV1 } from "@fuyu/plugin-base/services";
const echoV1 = defineService("ann.echo/v1", { methods: { echo: true, pulse: true, interest: true }, events: { pulsed: true } });
export const inject = ["clients", "tray", "uri"];
export function apply(ctx) {
  let tray = null;
  let uri = null;
  try {
    void ctx.tray;
  } catch (error) {
    tray = error.code;
  }
  try {
    void ctx.uri;
  } catch (error) {
    uri = error.code;
  }
  const heard = [];
  const echo = ctx.services.get(echoV1);
  const secrets = ctx.services.get(secretsV1);
  const accounts = ctx.services.get(accountsV1);
  echo.on("pulsed", (event) => heard.push(event.value));
  ctx.clients.handle("report", async () => {
    const secretsCode = await secrets.list().then(() => "ok", (error) => error.code);
    const accountsCode = await accounts.status().then(() => "ok", (error) => error.code);
    return { echoed: await echo.echo({ text: "hi" }), tray, uri, secrets: secretsCode, accounts: accountsCode, heard };
  });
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

test("trust root partitioning routes untrusted manual and unreviewed team plugins to restricted host while keeping official market, verified manual, and trusted plugins in main host", () => {
  assert.equal(restrictedEntry({ id: "a", source: "manual" }), true);
  assert.equal(restrictedEntry({ id: "a", source: "manual", trusted: true }), false);
  assert.equal(restrictedEntry({ id: "a", source: "manual", verified: true }), false);
  assert.equal(restrictedEntry({ id: "a", source: "market" }), false);
  assert.equal(restrictedEntry({ id: "a", source: "market", unreviewed: true }), true);
  assert.equal(restrictedEntry({ id: "a", source: "market", unreviewed: true, trusted: true }), false);
  const entries = [
    { id: "m", source: "manual" },
    { id: "v", source: "manual", verified: true },
    { id: "k", source: "market" },
    { id: "u", source: "market", unreviewed: true },
    { id: "ut", source: "market", unreviewed: true, trusted: true },
    { id: "t", source: "manual", trusted: true },
  ];
  assert.deepEqual(withTier(entries, "all"), entries);
  assert.deepEqual(withTier(entries, "restricted").map((entry) => entry.id), ["m", "u"]);
  assert.deepEqual(withTier(entries, "main").map((entry) => [entry.id, entry[TIER] ?? null]), [
    ["m", "restricted"],
    ["v", null],
    ["k", null],
    ["u", "restricted"],
    ["ut", null],
    ["t", null],
  ]);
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
  assert.deepEqual(report, { echoed: { text: "hi", plugin: "@ann/hand" }, tray: "restricted", uri: "restricted", secrets: "restricted", accounts: "restricted", heard: [] });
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

test("when Rust reports the restricted host is down, restricted plugins show failed with restricted-host-failed diagnosis until it starts", async () => {
  const space = workspace(FILES);
  cleanup.push(space.remove);
  const main = launch(space.dir, ["--tier", "main"]);
  const ready = await main.next((message) => message.method === "ready");
  const call = await window(ready.params.windows.port, ready.params.windows.token);
  const handOf = async () => (await call("status")).find((plugin) => plugin.id === "@ann/hand");
  assert.equal((await handOf()).state, "loading");

  await main.call("peer.down", { reason: "the plugin host exited (exit code: 1) before it was ready\nError: Access to this API has been restricted (ERR_ACCESS_DENIED)" });
  await eventually(async () => (await handOf())?.state === "failed", "the main host to mark the restricted plugin failed");
  assert.match((await handOf()).error, /ERR_ACCESS_DENIED/);
  const diag = await call("diag", { plugin: "@ann/hand" });
  assert.equal(diag.state, "failed");
  assert.equal(diag.problems[0]?.code, "restricted-host-failed");
  assert.equal(diag.problems[0]?.error, "the plugin host exited (exit code: 1) before it was ready");
  assert.match(diag.problems[0]?.detail ?? "", /ERR_ACCESS_DENIED/);

  const peer = await main.call("peer.issue");
  const restricted = launch(space.dir, ["--tier", "restricted", "--peer-port", String(peer.port), "--peer-token", peer.token]);
  await restricted.next((message) => message.method === "ready");
  await eventually(async () => (await handOf())?.state === "running", "the restricted plugin to recover once the restricted host connects");
  assert.deepEqual((await call("diag", { plugin: "@ann/hand" })).problems, []);
});

test("an unawaited network rejection in one restricted plugin faults only that plugin and keeps sibling restricted plugins running", async () => {
  const space = workspace({
    ...FILES,
    "packages/@ann/bad-fetch/package.json": manifest("@ann/bad-fetch", {}),
    "packages/@ann/bad-fetch/host.mjs": `export function apply() {\n  fetch("http://127.0.0.1:1");\n}\n`,
    "plugins.yml": config([
      { id: '"@ann/echo"', name: "./echo/host.mjs", extra: "  source: dev\n  path: ./echo\n" },
      { id: '"@ann/hand"', name: "./hand.mjs", extra: "  source: manual\n" },
      { id: '"@ann/bad-fetch"', name: "./bad-fetch.mjs", extra: "  source: manual\n" },
    ]),
  });
  cleanup.push(space.remove);
  const main = launch(space.dir, ["--tier", "main"]);
  const ready = await main.next((message) => message.method === "ready");
  const call = await window(ready.params.windows.port, ready.params.windows.token);
  const peer = await main.call("peer.issue");
  const restricted = launch(space.dir, ["--tier", "restricted", "--peer-port", String(peer.port), "--peer-token", peer.token]);
  await restricted.next((message) => message.method === "ready");
  const log = await restricted.next((message) => message.method === "log" && message.params?.plugin === "@ann/bad-fetch");
  assert.match(log.params.text, /unhandled rejection in plugin @ann\/bad-fetch/);
  await eventually(async () => (await call("status")).find((plugin) => plugin.id === "@ann/hand")?.state === "running", "sibling restricted plugin to keep running");
  assert.equal((await call("plugin.call", { plugin: "@ann/hand", method: "report" })).echoed.text, "hi");
});

test("the restricted host runs under Node --permission even when plugins-v3 sits behind a symlink or junction", async () => {
  const outer = workspace({});
  cleanup.push(outer.remove);
  const realBase = join(outer.dir, "real-plugins");
  mkdirSync(realBase, { recursive: true });
  const inner = workspace(FILES);
  cleanup.push(inner.remove);
  const linkDir = join(outer.dir, "linked-plugins");
  symlinkSync(inner.dir, linkDir, "junction");
  mkdirSync(join(linkDir, "data", "@ann", "hand"), { recursive: true });

  const main = launch(linkDir, ["--tier", "main"]);
  const ready = await main.next((message) => message.method === "ready");
  const call = await window(ready.params.windows.port, ready.params.windows.token);
  const peer = await main.call("peer.issue");

  const repoRoot = fileURLToPath(new URL("../../..", import.meta.url));
  const realDir = realpathSync(linkDir);
  const realRepo = realpathSync(repoRoot);
  const flags = new Set([
    "--disallow-code-generation-from-strings",
    "--permission",
    ...(Number(process.versions.node.split(".")[0]) >= 25 ? ["--allow-net"] : []),
    `--allow-fs-read=${repoRoot}`,
    `--allow-fs-read=${realRepo}`,
    `--allow-fs-read=${join(linkDir, "plugins.yml")}`,
    `--allow-fs-read=${join(realDir, "plugins.yml")}`,
    `--allow-fs-read=${join(linkDir, "packages", "@ann", "hand")}`,
    `--allow-fs-read=${join(realDir, "packages", "@ann", "hand")}`,
    `--allow-fs-read=${join(linkDir, "data", "@ann", "hand")}`,
    `--allow-fs-read=${join(realDir, "data", "@ann", "hand")}`,
    `--allow-fs-write=${join(linkDir, "data", "@ann", "hand")}`,
    `--allow-fs-write=${join(realDir, "data", "@ann", "hand")}`,
  ]);
  for (const start of [linkDir, realDir]) {
    let cur = start;
    for (;;) {
      flags.add(`--allow-fs-read=${join(cur, "package.json")}`);
      const parent = dirname(cur);
      if (parent === cur || cur === parse(cur).root) break;
      cur = parent;
    }
  }
  const child = spawn(
    process.execPath,
    [...flags, realpathSync(MAIN), "--dir", realDir, "--tier", "restricted", "--peer-port", String(peer.port)],
    { stdio: ["pipe", "pipe", "pipe"], env: { ...process.env, FUYU_PLUGIN_PEER_TOKEN: peer.token } },
  );
  cleanup.push(() => child.kill("SIGKILL"));
  let stderr = "";
  child.stderr.on("data", (chunk) => (stderr += chunk));
  await new Promise((resolve, reject) => {
    const timer = setTimeout(() => reject(new Error(`restricted --permission host timed out; stderr: ${stderr}`)), 15000);
    createInterface({ input: child.stdout }).on("line", (line) => {
      const msg = JSON.parse(line);
      if (msg.method === "ready") {
        clearTimeout(timer);
        resolve(msg);
      }
    });
    child.once("exit", (code) => {
      clearTimeout(timer);
      reject(new Error(`restricted --permission host exited (${code}); stderr: ${stderr}`));
    });
  });
  await eventually(async () => (await call("status")).find((plugin) => plugin.id === "@ann/hand")?.state === "running", "the restricted plugin to run under --permission");
  assert.equal((await call("plugin.call", { plugin: "@ann/hand", method: "report" })).echoed.text, "hi");
});
