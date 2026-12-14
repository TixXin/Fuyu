#!/usr/bin/env node
import { spawn } from "node:child_process";
import { mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { createInterface } from "node:readline";
import { fileURLToPath } from "node:url";
import { parseArgs } from "node:util";

const ROOT = fileURLToPath(new URL("../../", import.meta.url));
export const DEFAULT_HOST = join(ROOT, "src", "desktop", "tauri", "target", "plugins-v3", "host", "main.mjs");
export const DEFAULT_BUILTINS = join(ROOT, "src", "desktop", "tauri", "target", "plugins-v3", "builtins");
export const PROBE_ID = "compat-probe";
const PROBE_PLUGIN = `export const name = "${PROBE_ID}";
export function apply(ctx) {
  const timer = setInterval(() => {}, 60_000);
  ctx.on("dispose", () => clearInterval(timer));
}
`;

export function hostArgs(host, dir, builtins) {
  return [
    "--disallow-code-generation-from-strings",
    "--max-semi-space-size=2",
    "--max-old-space-size=192",
    "--no-experimental-strip-types",
    host,
    "--dir",
    dir,
    "--builtins",
    builtins,
    "--app-version",
    "0.0.0",
    "--watch",
    "--locale",
    "zh-CN",
  ];
}

export function expectedIds(builtinsJson) {
  return [...JSON.parse(builtinsJson).plugins.map((plugin) => plugin.id), PROBE_ID];
}

const READY_STATES = new Set(["running", "dormant"]);

export function verdict(expected, plugins) {
  const states = new Map(plugins.map((plugin) => [plugin.id, plugin]));
  const problems = [];
  for (const id of expected) {
    const plugin = states.get(id);
    if (!plugin) problems.push(`${id}: not loaded`);
    else if (!READY_STATES.has(plugin.state)) problems.push(`${id}: ${plugin.state}${plugin.error ? ` (${String(plugin.error).split("\n")[0]})` : ""}`);
  }
  return problems;
}

function runHost({ node, host, builtins, timeoutMs }) {
  const dir = mkdtempSync(join(tmpdir(), "fuyu-node-compat-"));
  writeFileSync(join(dir, "plugins.yml"), `- id: ${PROBE_ID}\n  name: ./${PROBE_ID}.mjs\n`);
  writeFileSync(join(dir, `${PROBE_ID}.mjs`), PROBE_PLUGIN);
  const env = { ...process.env, UV_THREADPOOL_SIZE: process.platform === "win32" ? "2" : process.env.UV_THREADPOOL_SIZE };
  for (const name of ["NODE_OPTIONS", "NODE_PATH"]) delete env[name];
  const started = Date.now();
  const child = spawn(node, hostArgs(host, dir, builtins), { stdio: ["pipe", "pipe", "pipe"], env });
  let stderr = "";
  child.stderr.on("data", (chunk) => (stderr += chunk));
  const finish = () => {
    child.kill();
    rmSync(dir, { recursive: true, force: true, maxRetries: 5, retryDelay: 200 });
  };
  return new Promise((resolve, reject) => {
    let ready = null;
    const timer = setTimeout(() => {
      finish();
      reject(new Error(`the host did not answer within ${timeoutMs} ms; stderr: ${stderr.slice(0, 2000)}`));
    }, timeoutMs);
    child.on("exit", (code) => {
      if (ready) return;
      clearTimeout(timer);
      finish();
      reject(new Error(`the host exited with ${code} before it was ready; stderr: ${stderr.slice(0, 2000)}`));
    });
    const send = (message) => child.stdin.write(`${JSON.stringify({ jsonrpc: "2.0", ...message })}\n`);
    createInterface({ input: child.stdout }).on("line", (line) => {
      let message;
      try {
        message = JSON.parse(line);
      } catch {
        return;
      }
      if (message.method && message.id !== undefined) {
        send({ id: message.id, error: { code: -32601, message: "not available in the compatibility check" } });
      } else if (message.method === "ready") {
        ready = { readyMs: Date.now() - started, node: message.params.node, protocol: message.params.protocol };
        setTimeout(() => send({ id: "status", method: "status" }), 1000);
      } else if (message.id === "status") {
        clearTimeout(timer);
        finish();
        resolve({ ...ready, plugins: message.result ?? [] });
      }
    });
  });
}

export async function check({ node = process.execPath, host = DEFAULT_HOST, builtins = DEFAULT_BUILTINS, timeoutMs = 60_000 } = {}) {
  const expected = expectedIds(readFileSync(join(builtins, "builtins.json"), "utf8"));
  const result = await runHost({ node, host, builtins, timeoutMs });
  return { ...result, expected, problems: verdict(expected, result.plugins) };
}

async function main() {
  const { values } = parseArgs({
    options: {
      node: { type: "string" },
      host: { type: "string" },
      builtins: { type: "string" },
      timeout: { type: "string" },
    },
  });
  const result = await check({
    node: values.node,
    host: values.host,
    builtins: values.builtins,
    timeoutMs: values.timeout ? Number(values.timeout) : undefined,
  });
  console.log(`Node ${result.node}, protocol ${result.protocol}, ready in ${result.readyMs} ms`);
  console.log(`${result.expected.length - result.problems.length}/${result.expected.length} plugins running or asleep until needed`);
  for (const problem of result.problems) console.log(`  ${problem}`);
  if (result.problems.length) process.exitCode = 1;
}

if (process.argv[1] && fileURLToPath(import.meta.url) === process.argv[1]) {
  main().catch((error) => {
    console.error(error.message);
    process.exitCode = 1;
  });
}
