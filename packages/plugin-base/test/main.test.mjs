import assert from "node:assert/strict";
import { spawn } from "node:child_process";
import { randomBytes } from "node:crypto";
import { once } from "node:events";
import { connect } from "node:net";
import { join } from "node:path";
import { createInterface } from "node:readline";
import { fileURLToPath } from "node:url";
import { after, test } from "node:test";
import { PLUGINS, builtinFiles, config, workspace } from "./workspace.mjs";

const MAIN = fileURLToPath(new URL("../src/host/main.mjs", import.meta.url));
const cleanup = [];
after(() => cleanup.forEach((step) => step()));

const NOISY = {
  "noisy.mjs": `export const name = "noisy";
export function apply() {
  console.log("a plugin printing to stdout");
  process.stdout.write("more noise\\n");
}
`,
};

const ASKS = {
  "host.mjs": `export const name = "asks";
export async function apply(ctx) {
  ctx.rust.on("tick", (data) => void ctx.rust.call("test.heard", data));
  const pieces = [];
  const answer = await ctx.rust.call("app.echo", { x: 1 }, { onProgress: (data) => pieces.push(data) });
  await ctx.rust.call("test.report", { answer, pieces });
}
`,
};

function launch(entries, files = PLUGINS, builtins = []) {
  const space = workspace({ ...files, "plugins.yml": config(entries), ...(builtins.length ? builtinFiles(builtins, files) : {}) });
  cleanup.push(space.remove);
  const extra = builtins.length ? ["--builtins", join(space.dir, "builtins")] : [];
  const child = spawn(process.execPath, ["--disallow-code-generation-from-strings", MAIN, "--dir", space.dir, ...extra], { stdio: ["pipe", "pipe", "pipe"] });
  cleanup.push(() => child.kill());
  const messages = [];
  const waiters = [];
  let stderr = "";
  let closed = null;
  let exiting = false;
  child.stdin.on("error", () => {});
  const failWaiters = (reason) => {
    closed ??= reason;
    for (const waiter of waiters.splice(0)) waiter.reject(new Error(`${closed}; stderr: ${stderr}`));
  };
  createInterface({ input: child.stdout }).on("line", (line) => {
    const message = JSON.parse(line);
    messages.push(message);
    for (const waiter of [...waiters]) {
      if (waiter.match(message)) {
        waiters.splice(waiters.indexOf(waiter), 1);
        waiter.resolve(message);
      }
    }
  });
  child.stderr.on("data", (chunk) => (stderr += chunk));
  child.once("exit", () => {
    exiting = true;
  });
  child.once("error", (error) => {
    exiting = true;
    failWaiters(`child process failed to start (${error.message})`);
  });
  child.once("close", (code, signal) => {
    exiting = true;
    failWaiters(`child process exited before matching message (code=${code}, signal=${signal})`);
  });
  const next = (match, ms = null) =>
    new Promise((resolve, reject) => {
      const found = messages.find(match);
      if (found) return resolve(found);
      if (closed) return reject(new Error(`${closed}; stderr: ${stderr}`));
      if (ms === 0) return reject(new Error(`no matching message in 0 ms; stderr: ${stderr}`));
      const timer =
        typeof ms === "number"
          ? setTimeout(() => {
              const at = waiters.indexOf(waiter);
              if (at !== -1) waiters.splice(at, 1);
              reject(new Error(`no matching message in ${ms} ms; stderr: ${stderr}`));
            }, ms)
          : null;
      const waiter = {
        match,
        resolve: (message) => {
          if (timer) clearTimeout(timer);
          resolve(message);
        },
        reject: (error) => {
          if (timer) clearTimeout(timer);
          reject(error);
        },
      };
      waiters.push(waiter);
    });
  const send = (message) => {
    if (exiting || child.stdin.destroyed || !child.stdin.writable) return;
    child.stdin.write(`${JSON.stringify({ jsonrpc: "2.0", ...message })}\n`);
  };
  const exited = new Promise((resolve) => child.once("exit", (code) => resolve(code)));
  return { child, next, send, exited, stderr: () => stderr };
}

test("the host says it is ready with its plugins, and answers ping and status", async () => {
  const { next, send } = launch([
    { id: "user", name: "./user.mjs" },
    { id: "counter", name: "./counter.mjs" },
  ]);
  const ready = await next((message) => message.method === "ready");
  assert.equal(ready.params.protocol, 2);
  assert.ok(ready.params.windows.port > 0);
  assert.match(ready.params.windows.token, /^[0-9a-f]{64}$/);
  assert.deepEqual(ready.params.plugins.map((entry) => entry.state), ["running", "running"]);
  send({ id: 1, method: "ping" });
  assert.ok((await next((message) => message.id === 1 && !message.method)).result.at > 0);
  send({ id: 2, method: "status" });
  assert.equal((await next((message) => message.id === 2 && !message.method)).result.length, 2);
});

test("the host tells Rust which window code it registered before it says it is ready", async () => {
  const files = {
    "painter/host.mjs": `export const name = "painter";
export const inject = ["clients"];
export function apply(ctx) {
  ctx.clients.add("island", new URL("./island.js", import.meta.url).href);
  ctx.clients.add("settings", new URL("./island.js", import.meta.url).href);
}
`,
    "painter/island.js": "export default () => {};\n",
  };
  const { next } = launch([{ id: "painter", name: "./painter/host.mjs" }], files);
  const ready = next((message) => message.method === "ready");
  const clients = next((message) => message.method === "clients");
  assert.deepEqual((await ready).params.plugins.map((entry) => entry.state), ["running"]);
  const before = await next((message) => message.method === "clients" || message.method === "ready", 0);
  assert.equal(before.method, "clients", "the list reaches Rust before ready");
  assert.deepEqual((await clients).params, { paths: ["painter/island.js"], roots: [], held: [] });
});

test("a built-in plugin calls Rust over stdin and stdout, sees progress, and hears Rust's events", async () => {
  const { next, send } = launch([], ASKS, [{ id: "asks", kind: "essential", file: "host.mjs" }]);
  const echo = await next((message) => message.method === "app.echo");
  assert.deepEqual(echo.params, { x: 1 });
  send({ method: "progress", params: { id: echo.id, data: "half" } });
  send({ id: echo.id, result: { echo: { x: 1 } } });
  const report = await next((message) => message.method === "test.report");
  assert.deepEqual(report.params, { answer: { echo: { x: 1 } }, pieces: ["half"] });
  send({ id: report.id, result: null });
  await next((message) => message.method === "ready");
  send({ method: "event", params: { name: "tick", data: 7 } });
  assert.equal((await next((message) => message.method === "test.heard")).params, 7);
});

test("what plugins print goes to stderr, so the pipe to Rust stays clean", async () => {
  const { next, send, stderr } = launch([{ id: "noisy", name: "./noisy.mjs" }], NOISY);
  await next((message) => message.method === "ready");
  send({ id: 1, method: "ping" });
  await next((message) => message.id === 1 && !message.method);
  assert.match(stderr(), /a plugin printing to stdout/);
  assert.match(stderr(), /more noise/);
});

test("the host passes on errors from the kernel, such as a plugin that failed", async () => {
  const { next } = launch([{ id: "broken", name: "./broken.mjs" }]);
  const log = await next((message) => message.method === "log" && message.params.type === "error");
  assert.match(log.params.text, /broken on purpose/);
});

test("the host stops its plugins and exits when its stdin closes", async () => {
  const { child, next, exited } = launch([
    { id: "counter", name: "./counter.mjs" },
    { id: "user", name: "./user.mjs" },
  ]);
  await next((message) => message.method === "ready");
  child.stdin.end();
  assert.equal(await exited, 0);
});

test("the host exits soon after its stdin closes even when a window never answers the close", async () => {
  const { child, next, exited } = launch([{ id: "counter", name: "./counter.mjs" }]);
  const ready = await next((message) => message.method === "ready");
  const socket = connect(ready.params.windows.port, "127.0.0.1");
  cleanup.push(() => socket.destroy());
  socket.write(`GET / HTTP/1.1\r\nHost: 127.0.0.1\r\nUpgrade: websocket\r\nConnection: Upgrade\r\nSec-WebSocket-Key: ${randomBytes(16).toString("base64")}\r\nSec-WebSocket-Version: 13\r\nOrigin: tauri://localhost\r\n\r\n`);
  const [answer] = await once(socket, "data");
  assert.match(String(answer), /^HTTP\/1\.1 101/);
  socket.pause();
  child.stdin.end();
  assert.equal(await exited, 0);
});

test("the host exits when the app that started it is gone, even if another process keeps its stdin open", { skip: process.platform === "win32" && "Windows ends the host with the app's job object" }, async () => {
  const space = workspace({ ...PLUGINS, "plugins.yml": config([{ id: "counter", name: "./counter.mjs" }]) });
  cleanup.push(space.remove);
  const app = spawn(process.execPath, ["-e", `const child = require("node:child_process").spawn(process.execPath, [process.argv[1], "--dir", process.argv[2]], { stdio: [3, "inherit", "ignore"] });
process.stdout.write(JSON.stringify({ hostPid: child.pid }) + "\\n");
setInterval(() => {}, 1000);`, MAIN, space.dir], { stdio: ["ignore", "pipe", "inherit", "pipe"] });
  const alive = (pid) => {
    try {
      process.kill(pid, 0);
      return true;
    } catch (error) {
      return error.code !== "ESRCH";
    }
  };
  let hostPid = null;
  cleanup.push(() => {
    app.kill("SIGKILL");
    if (hostPid && alive(hostPid)) process.kill(hostPid, "SIGKILL");
  });
  let ready = false;
  await new Promise((resolve) => {
    createInterface({ input: app.stdout }).on("line", (line) => {
      const message = JSON.parse(line);
      if (message.hostPid) hostPid = message.hostPid;
      if (message.method === "ready") ready = true;
      if (hostPid && ready) resolve();
    });
  });
  app.kill("SIGKILL");
  while (alive(hostPid)) await new Promise((resolve) => setTimeout(resolve, 50));
  assert.equal(alive(hostPid), false, "the host noticed its parent was gone");
  app.stdio[3].destroy();
});

test("the host exits when asked to stop", async () => {
  const { next, send, exited } = launch([{ id: "counter", name: "./counter.mjs" }]);
  await next((message) => message.method === "ready");
  send({ id: 9, method: "stop" });
  assert.equal((await next((message) => message.id === 9 && !message.method)).result, true);
  assert.equal(await exited, 0);
});

test("a window connected to the host hears about plugin changes as they happen", async () => {
  const { default: WebSocket } = await import("ws");
  const { connectHost } = await import("@fuyu/plugin-base/client");
  const entries = [
    { id: "counter", name: "./counter.mjs" },
    { id: "user", name: "./user.mjs" },
  ];
  const space = workspace({ ...PLUGINS, "plugins.yml": config(entries) });
  cleanup.push(space.remove);
  const child = spawn(process.execPath, [MAIN, "--dir", space.dir, "--watch"], { stdio: ["pipe", "pipe", "inherit"] });
  cleanup.push(() => child.kill());
  const ready = await new Promise((resolve, reject) => {
    child.once("close", (code, signal) => reject(new Error(`host exited before ready (code=${code}, signal=${signal})`)));
    createInterface({ input: child.stdout }).on("line", (line) => {
      const message = JSON.parse(line);
      if (message.method === "ready") resolve(message.params);
    });
  });
  const updates = [];
  let snapshot = null;
  let resolveOpen = null;
  let resolveDisabled = null;
  let rejectExit = null;
  const hostExited = new Promise((_, reject) => {
    rejectExit = reject;
  });
  child.once("close", (code, signal) => rejectExit?.(new Error(`host exited early (code=${code}, signal=${signal})`)));
  const opened = new Promise((resolve) => {
    resolveOpen = resolve;
  });
  const disabled = new Promise((resolve) => {
    resolveDisabled = resolve;
  });
  const connection = connectHost({
    resolve: async () => ready.windows,
    window: "island",
    open: (url) => new WebSocket(url, { origin: "tauri://localhost" }),
    onSnapshot: (value) => {
      snapshot = value;
      resolveOpen?.(value);
    },
    onEvent: (name, data) => {
      if (name !== "plugins") return;
      updates.push(data);
      if (data.find((entry) => entry.id === "user")?.state === "disabled") resolveDisabled?.(data);
    },
  });
  try {
    await Promise.race([opened, hostExited]);
    assert.deepEqual(snapshot.plugins.map((entry) => entry.state), ["running", "running"]);
    space.write({ "plugins.yml": config([entries[0], { ...entries[1], disabled: true }]) });
    await Promise.race([disabled, hostExited]);
    assert.ok(updates.some((list) => list.find((entry) => entry.id === "user")?.state === "disabled"), JSON.stringify(updates));
  } finally {
    rejectExit = null;
    connection.close();
  }
});

test("a stray error in a plugin is logged under that plugin and the host keeps running", async () => {
  const { next, send } = launch([{ id: "stray", name: "./stray.mjs" }], {
    "stray.mjs": `export const name = "stray";
export function apply() {
  setTimeout(() => Promise.reject(new Error("stray rejection")), 10);
}
`,
  });
  await next((message) => message.method === "ready");
  const log = await next((message) => message.method === "log" && /stray rejection/.test(message.params.text));
  assert.equal(log.params.plugin, "stray");
  assert.match(log.params.text, /^unhandled rejection in plugin stray/);
  send({ id: 5, method: "ping" });
  assert.ok((await next((message) => message.id === 5 && !message.method)).result.at > 0);
});

test("a stackless async rejection during plugin startup is attributed through AsyncLocalStorage without stopping the host", async () => {
  const { next, send } = launch(
    [
      { id: "stackless", name: "./stackless.mjs" },
      { id: "counter", name: "./counter.mjs" },
    ],
    {
      ...PLUGINS,
      "stackless.mjs": `export const name = "stackless";
export function apply() {
  queueMicrotask(() => {
    const err = new Error("stackless rejection");
    err.stack = "Error: stackless rejection";
    Promise.reject(err);
  });
}
`,
    },
  );
  await next((message) => message.method === "ready");
  const log = await next((message) => message.method === "log" && /stackless rejection/.test(message.params.text));
  assert.equal(log.params.plugin, "stackless");
  send({ id: 6, method: "status" });
  const statuses = (await next((message) => message.id === 6 && !message.method)).result;
  assert.equal(statuses.find((entry) => entry.id === "counter")?.state, "running");
});

test("Rust can call host services directly over stdio service.call without opening any WebView window", async () => {
  const { next, send } = launch([{ id: "cmd-demo", name: "./cmd-demo.mjs" }], {
    "cmd-demo.mjs": `export const name = "cmd-demo";
export const inject = ["commands"];
export function apply(ctx) {
  ctx.commands.register("ping", (args) => ({ pong: args?.who ?? "kernel" }), { title: { "zh-CN": "测试", en: "Ping" } });
}
`,
  });
  await next((message) => message.method === "ready");
  send({ id: 10, method: "service.call", params: { service: "commands/v1", method: "list", params: {} } });
  const listed = await next((message) => message.id === 10 && !message.method);
  assert.ok(listed.result.items.some((item) => item.pluginId === "cmd-demo" && item.id === "ping"));

  send({ id: 11, method: "service.call", params: { service: "commands/v1", method: "run", params: { plugin: "cmd-demo", command: "ping", args: { who: "tray" } } } });
  const ran = await next((message) => message.id === 11 && !message.method);
  assert.deepEqual(ran.result, { pong: "tray" });
});
