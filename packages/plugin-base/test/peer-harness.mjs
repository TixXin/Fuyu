import assert from "node:assert/strict";
import { spawn } from "node:child_process";
import { once } from "node:events";
import { realpathSync } from "node:fs";
import { createInterface } from "node:readline";
import { fileURLToPath } from "node:url";
import { after } from "node:test";
import WebSocket from "ws";
import { WINDOW_PROTOCOL } from "@fuyu/plugin-base/protocol";
import { config, sleep } from "./workspace.mjs";

export const MAIN = fileURLToPath(new URL("../src/host/main.mjs", import.meta.url));
export const REPO_ROOT = fileURLToPath(new URL("../../..", import.meta.url));
export const HOST_ROOT = realpathSync(REPO_ROOT);
export const cleanup = [];
after(async () => {
  for (const step of cleanup.reverse()) await step();
});

export const manifest = (name, app) =>
  JSON.stringify({
    name,
    version: "1.0.0",
    type: "module",
    license: "MIT",
    repository: "github:ann/plugins",
    engines: { fuyu: ">=0.5.0" },
    fuyu: { manifest: 1, displayName: { "zh-CN": name, en: name }, description: { "zh-CN": "测试", en: "Test" }, icon: "icon.png", categories: ["utilities"], host: "host.mjs", ...app },
  });

export const ECHO = `import { defineService } from "@fuyu/plugin-base/services";
const echoV1 = defineService("ann.echo/v1", { methods: { echo: true }, events: {} });
export function apply(ctx) {
  ctx.services.provide(echoV1, { echo: ({ text }, caller) => ({ text, plugin: caller.plugin ?? null }) });
}
`;

export const HAND = `import { defineService } from "@fuyu/plugin-base/services";
const echoV1 = defineService("ann.echo/v1", { methods: { echo: true }, events: {} });
export const inject = ["clients", "tray"];
export function apply(ctx) {
  let tray = null;
  try {
    void ctx.tray;
  } catch (error) {
    tray = error.code;
  }
  ctx.clients.handle("report", async () => ({ echoed: await ctx.services.get(echoV1).echo({ text: "hi" }), tray }));
}
`;

export const FILES = {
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

export function hostEnv() {
  const env = { ...process.env };
  for (const name of NODE_ENV_NOT_INHERITED) delete env[name];
  return env;
}

const PIPE_CLOSED_CODES = new Set(["EPIPE", "ERR_STREAM_DESTROYED", "ERR_STREAM_WRITE_AFTER_END"]);

export function launch(dir, args, nodeArgs = []) {
  const child = spawn(process.execPath, ["--disallow-code-generation-from-strings", ...nodeArgs, MAIN, "--dir", dir, ...args], { stdio: ["pipe", "pipe", "pipe"], env: hostEnv() });
  const messages = [];
  const waiters = [];
  let requestHandler = null;
  const notifyListeners = [];
  let stderr = "";
  let closed = null;
  let exiting = false;
  const isClosed = () => Boolean(exiting || closed || child.exitCode !== null || child.signalCode !== null || child.killed || child.stdin.destroyed || !child.stdin.writable);
  const failWaiters = (reason) => {
    exiting = true;
    closed ??= reason;
    for (const waiter of waiters.splice(0)) waiter.reject(new Error(`${closed}; stderr: ${stderr}`));
  };
  child.stdin.on("error", (error) => {
    if (PIPE_CLOSED_CODES.has(error?.code)) {
      exiting = true;
      return;
    }
    failWaiters(`child stdin error (${error?.message ?? error})`);
  });
  child.stdout.on("error", () => {});
  child.stderr.on("error", () => {});
  const writeMessage = (payload) => {
    if (isClosed()) return false;
    try {
      child.stdin.write(`${JSON.stringify(payload)}\n`, (error) => {
        if (!error) return;
        if (PIPE_CLOSED_CODES.has(error.code)) {
          exiting = true;
          return;
        }
        failWaiters(`child stdin write failed (${error.message})`);
      });
      return true;
    } catch (error) {
      if (PIPE_CLOSED_CODES.has(error?.code)) {
        exiting = true;
        return false;
      }
      throw error;
    }
  };
  cleanup.push(async () => {
    exiting = true;
    if (!child.stdin.destroyed) child.stdin.destroy();
    if (child.exitCode === null && child.signalCode === null) child.kill("SIGKILL");
    await Promise.race([exited, sleep(2000)]);
  });
  createInterface({ input: child.stdout }).on("line", (line) => {
    let message;
    try {
      message = JSON.parse(line);
    } catch {
      stderr += `${line}\n`;
      return;
    }
    if (message.id !== undefined && typeof message.method === "string" && requestHandler) {
      Promise.resolve()
        .then(() => requestHandler(message.method, message.params))
        .then(
          (result) => writeMessage({ jsonrpc: "2.0", id: message.id, result: result ?? null }),
          (error) =>
            writeMessage({
              jsonrpc: "2.0",
              id: message.id,
              error: { code: error?.code ?? "failed", message: String(error?.message ?? error), ...(error?.data === undefined ? {} : { data: error.data }) },
            }),
        );
      return;
    }
    if (message.id === undefined && typeof message.method === "string") {
      for (const fn of notifyListeners) fn(message.method, message.params);
    }
    messages.push(message);
    for (const waiter of [...waiters]) if (waiter.match(message)) waiters.splice(waiters.indexOf(waiter), 1) && waiter.resolve(message);
  });
  child.stderr.on("data", (chunk) => (stderr += chunk));
  child.once("exit", () => {
    exiting = true;
  });
  child.once("error", (error) => failWaiters(`child process failed to start (${error.message})`));
  const exited = new Promise((resolve) => {
    child.once("close", (code, signal) => {
      failWaiters(`child process exited before matching message (code=${code}, signal=${signal})`);
      resolve({ code, signal, stderr });
    });
  });
  const next = (match, ms = 60000) =>
    new Promise((resolve, reject) => {
      const found = messages.find(match);
      if (found) return resolve(found);
      if (closed) return reject(new Error(`${closed}; stderr: ${stderr}`));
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
  let id = 100;
  const call = async (method, params) => {
    if (closed) throw new Error(`${closed}; stderr: ${stderr}`);
    const asked = ++id;
    const pending = next((message) => message.id === asked && !message.method);
    writeMessage({ jsonrpc: "2.0", id: asked, method, params });
    const answer = await pending;
    if (answer.error) {
      throw Object.assign(new Error(answer.error.message), { code: answer.error.code, data: answer.error.data });
    }
    return answer.result;
  };
  const notify = (name, data, pushMethod = "peer.push") => {
    const asked = ++id;
    writeMessage({ jsonrpc: "2.0", id: asked, method: pushMethod, params: { name, data } });
  };
  return {
    dir,
    child,
    exited,
    closedReason: () => (closed ? `${closed}; stderr: ${stderr}` : null),
    next,
    call,
    notify,
    onRequest: (fn) => {
      requestHandler = fn;
    },
    onNotify: (fn) => {
      notifyListeners.push(fn);
    },
  };
}

export async function eventually(check, label, ms = 10000) {
  const deadline = Date.now() + ms;
  while (Date.now() < deadline) {
    if (await check()) return;
    await sleep(25);
  }
  assert.fail(`timed out waiting for ${label}`);
}

export async function window(port, token, name = "settings", { surface, onEvent } = {}) {
  const socket = new WebSocket(`ws://127.0.0.1:${port}`, { origin: "tauri://localhost" });
  cleanup.push(() => socket.close());
  await once(socket, "open");
  const pending = new Map();
  let next = 0;
  const welcomed = new Promise((resolve, reject) => {
    let done = false;
    const settle = (fn, value) => {
      if (done) return;
      done = true;
      fn(value);
    };
    socket.on("message", (data) => {
      const message = JSON.parse(String(data));
      if (message.type === "welcome") settle(resolve);
      if (message.type === "event") onEvent?.(message.name, message.data);
      if (message.type === "result") {
        const handler = pending.get(message.id);
        pending.delete(message.id);
        handler?.(message);
      }
    });
    socket.once("error", (error) => settle(reject, error));
    socket.on("close", (code, reason) => {
      const text = String(reason ?? "");
      const err = new Error(`window socket closed (${code}${text ? `: ${text}` : ""})`);
      settle(reject, err);
      for (const handler of pending.values()) handler({ error: { code: "closed", message: err.message } });
      pending.clear();
    });
  });
  socket.send(JSON.stringify({ type: "hello", token, protocol: WINDOW_PROTOCOL, window: name, ...(surface ? { surface } : {}) }));
  await welcomed;
  const call = (method, params) =>
    new Promise((resolve, reject) => {
      const asked = ++next;
      pending.set(asked, (message) => (message.error ? reject(Object.assign(new Error(message.error.message), { code: message.error.code })) : resolve(message.result)));
      socket.send(JSON.stringify({ type: "call", id: asked, method, params }));
    });
  return Object.assign(call, {
    close: async () => {
      socket.close();
      await once(socket, "close");
    },
  });
}
