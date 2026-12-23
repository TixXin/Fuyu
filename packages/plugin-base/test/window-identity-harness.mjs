import assert from "node:assert/strict";
import { spawn } from "node:child_process";
import { join } from "node:path";
import { createInterface } from "node:readline";
import { after } from "node:test";
import { fileURLToPath } from "node:url";
import WebSocket from "ws";
import { connectHost } from "@fuyu/plugin-base/client";
import { WINDOW_PROTOCOL } from "@fuyu/plugin-base/protocol";
import { config, until, workspace } from "./workspace.mjs";

const MAIN = fileURLToPath(new URL("../src/host/main.mjs", import.meta.url));
export const ORIGIN = "tauri://localhost";
export const open = (url) => new WebSocket(url, { origin: ORIGIN });
export const cleanup = [];
after(async () => {
  for (const step of cleanup.reverse()) await step();
});

const painter = (name) => `import { defineService } from "@fuyu/plugin-base/services";
export const name = "${name}";
export const inject = ["clients"];
const whoami = defineService("${name}-whoami/v1", { methods: { ask: true } });
export function apply(ctx) {
  ctx.clients.add("plugin-window", new URL("./window.js", import.meta.url).href);
  ctx.clients.add("desktop", new URL("./window.js", import.meta.url).href);
  ctx.clients.add("island", new URL("./window.js", import.meta.url).href);
  ctx.clients.handle("syncSlotOwners", (params, { window }) => ({ window, params }));
  ctx.clients.handle("hello", (params, { window }) => ({ from: "${name}", window }));
  ctx.services.provide(whoami, { ask: (params, caller) => ({ window: caller?.window ?? null, plugin: caller?.plugin ?? null }) });
}
`;

export async function startMain(ids = ["painter", "other"], { plugins = {}, files = {} } = {}) {
  const space = workspace({
    "plugins.yml": config(Object.keys(plugins).map((id) => ({ id, name: `./${id}.mjs` }))),
    ...Object.fromEntries(Object.entries(plugins).map(([id, source]) => [`${id}.mjs`, source])),
    "builtins/builtins.json": JSON.stringify({ format: 1, plugins: ids.map((id) => ({ id, kind: "builtin", root: id, host: "host.mjs", provides: [`${id}-whoami/v1`] })) }),
    ...Object.fromEntries(ids.flatMap((id) => [[`builtins/${id}/host.mjs`, painter(id)], [`builtins/${id}/window.js`, "export const name = 'w';\nexport function apply() {}\n"]])),
    ...files,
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
  return { info: await started, call, space };
}

export async function connect(target, window) {
  let snapshot = null;
  const connection = connectHost({ resolve: async () => target, window, open, onSnapshot: (value) => (snapshot = value) });
  cleanup.push(() => connection.close());
  assert.ok(await until(() => snapshot !== null), "the window connects");
  return { connection, snapshot };
}

export function closeCodeFor(port, hello) {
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

export const refused = (code) => (error) => error?.code === code;
