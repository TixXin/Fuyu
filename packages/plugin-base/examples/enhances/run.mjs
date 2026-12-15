import { spawn } from "node:child_process";
import { mkdtempSync, rmSync, statSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { createInterface } from "node:readline";
import { fileURLToPath, pathToFileURL } from "node:url";
import WebSocket from "ws";
import { connectHost, createBridge, createLoader, createServiceProxy, createSlots } from "@fuyu/plugin-base/client";

const HERE = fileURLToPath(new URL(".", import.meta.url));
const HOST_MAIN = fileURLToPath(new URL("../../src/host/main.mjs", import.meta.url));
const BASE_DIR = join(HERE, "focus-base");
const BADGE_DIR = join(HERE, "focus-badge");
const ORIGIN = "tauri://localhost";

function waitFor(predicate, what = "condition", timeoutMs = 8000) {
  const deadline = Date.now() + timeoutMs;
  return new Promise((resolve, reject) => {
    const step = () => {
      try {
        const value = predicate();
        if (value) return resolve(value);
      } catch (error) {
        return reject(error);
      }
      if (Date.now() >= deadline) return reject(new Error(`timed out waiting for ${typeof what === "function" ? what() : what}`));
      setTimeout(step, 20);
    };
    step();
  });
}

function resolveClientFile(url) {
  const path = new URL(url).pathname.replace(/^\/+/, "");
  if (path.startsWith("dev/@example/focus-base/")) return join(BASE_DIR, path.slice("dev/@example/focus-base/".length));
  if (path.startsWith("dev/@example/focus-badge/")) return join(BADGE_DIR, path.slice("dev/@example/focus-badge/".length));
  throw new Error(`unmapped client asset: ${path}`);
}

function startHostProcess(dataDir) {
  const child = spawn(
    process.execPath,
    ["--disallow-code-generation-from-strings", HOST_MAIN, "--dir", dataDir, "--watch"],
    { stdio: ["pipe", "pipe", "pipe"] },
  );
  const messages = [];
  const send = (payload) => child.stdin.write(`${JSON.stringify({ jsonrpc: "2.0", ...payload })}\n`);
  createInterface({ input: child.stdout }).on("line", (line) => {
    const message = JSON.parse(line);
    messages.push(message);
    if (message.id !== undefined) send({ id: message.id, error: { code: "no-method", message: `no shell method ${message.method}` } });
  });
  let stderr = "";
  child.stderr.on("data", (chunk) => {
    stderr += chunk;
  });
  const exited = new Promise((resolve) => child.on("exit", (code) => resolve(code)));
  return { child, messages, send, exited, stderr: () => stderr };
}

export async function runEnhancesPair() {
  const dataDir = mkdtempSync(join(tmpdir(), "plugin-base-enhances-"));
  const writeConfig = (baseDisabled) => {
    const lines = [
      "- id: \"@example/focus-base\"",
      "  source: dev",
      `  path: ${JSON.stringify(BASE_DIR)}`,
      ...(baseDisabled ? ["  disabled: true"] : []),
      "- id: \"@example/focus-badge\"",
      "  source: dev",
      `  path: ${JSON.stringify(BADGE_DIR)}`,
      "",
    ];
    writeFileSync(join(dataDir, "plugins.yml"), lines.join("\n"));
  };
  writeConfig(false);
  const shell = startHostProcess(dataDir);
  let connection = null;
  let loader = null;
  try {
    const ready = await waitFor(() => shell.messages.find((item) => item.method === "ready"), "host ready");
    const target = ready.params.windows;
    const registry = createSlots({ "island.collapsed/v1": { kind: "list", perPlugin: 4 } });
    const bridge = createBridge((method, params) => connection.call(method, params));
    const proxy = createServiceProxy((method, params, options) => connection.call(method, params, options));
    loader = createLoader({
      registry,
      bridge,
      base: "fuyu-plugin://localhost",
      checkFile: async (url) => {
        statSync(resolveClientFile(url));
      },
      importModule: (url) => import(pathToFileURL(resolveClientFile(url)).href),
    });
    let latestClients = [];
    let latestPlugins = ready.params.plugins;
    connection = connectHost({
      resolve: async () => target,
      window: "island",
      open: (url) => new WebSocket(url, { origin: ORIGIN }),
      onSnapshot: (snapshot) => {
        latestPlugins = snapshot.plugins;
        latestClients = snapshot.clients.filter((entry) => entry.window === "island");
        proxy.update(snapshot.services);
      },
      onEvent: (name, data) => {
        if (name === "plugins") latestPlugins = data;
        if (name === "clients") latestClients = data.filter((entry) => entry.window === "island");
        if (name === "services") proxy.update(data);
        if (name === "service") proxy.deliver(data);
        if (name === "plugin") bridge.deliver(data);
      },
    });
    const statusOf = (id) => latestPlugins.find((item) => item.id === id);
    await waitFor(
      () => connection.state === "open" && statusOf("@example/focus-base")?.state === "running" && statusOf("@example/focus-badge")?.state === "running" && latestClients.length === 2,
      () => `both plugins running (plugins=${JSON.stringify(latestPlugins)}, clients=${latestClients.length}, stderr=${shell.stderr()})`,
    );
    await loader.sync(latestClients);
    const badgeItem = () => registry.items("island.collapsed/v1").find((item) => item.id === "focus-badge-pill");
    await waitFor(() => statusOf("@example/focus-badge")?.enhances?.[0]?.active === true, "enhances active");
    const initial = await badgeItem().component();

    writeConfig(true);
    await waitFor(() => statusOf("@example/focus-base")?.state === "disabled" && statusOf("@example/focus-badge")?.enhances?.[0]?.active === false, "base disabled");
    await loader.sync(latestClients);
    const afterDisable = await badgeItem().component();
    const badgeStateWhileBaseOff = statusOf("@example/focus-badge")?.state;

    writeConfig(false);
    await waitFor(() => statusOf("@example/focus-base")?.state === "running" && statusOf("@example/focus-badge")?.enhances?.[0]?.active === true, "base restored");
    await loader.sync(latestClients);
    const afterRestore = await badgeItem().component();

    connection.close();
    connection = null;
    await loader.stop();
    loader = null;
    shell.send({ id: 99, method: "stop" });
    const exitCode = await shell.exited;
    return { initial, badgeStateWhileBaseOff, afterDisable, afterRestore, exitCode };
  } finally {
    connection?.close();
    await loader?.stop();
    shell.child.kill();
    rmSync(dataDir, { recursive: true, force: true });
  }
}

if (process.argv[1] && fileURLToPath(import.meta.url) === process.argv[1]) {
  const result = await runEnhancesPair();
  process.stdout.write(`${JSON.stringify(result, null, 2)}\n`);
}
