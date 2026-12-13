import { execFileSync, spawn } from "node:child_process";
import { mkdirSync, mkdtempSync, realpathSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { dirname, join } from "node:path";
import { createInterface } from "node:readline";
import { fileURLToPath } from "node:url";
import { parseArgs } from "node:util";

const HOST = fileURLToPath(new URL("../src/host/main.mjs", import.meta.url));
const REPO = fileURLToPath(new URL("../../..", import.meta.url));
const WINDOWS = process.platform === "win32";
const { values } = parseArgs({ options: { plugins: { type: "string", default: "1" }, rounds: { type: "string", default: "3" }, idle: { type: "string", default: "10" } } });

const sleep = (ms) => new Promise((resolve) => setTimeout(resolve, ms));
const median = (list) => [...list].sort((a, b) => a - b)[Math.floor(list.length / 2)];

function memoryOf(pid) {
  if (WINDOWS) {
    const script = `(Get-CimInstance Win32_PerfRawData_PerfProc_Process -Filter "IDProcess=${pid}").WorkingSetPrivate`;
    return Number(execFileSync("powershell", ["-NoProfile", "-Command", script], { encoding: "utf8" }).trim());
  }
  const text = execFileSync("footprint", ["-p", String(pid)], { encoding: "utf8" });
  const match = /Footprint:\s*([\d.]+)\s*(KB|MB|GB)/i.exec(text);
  return Math.round(Number(match[1]) * { KB: 1024, MB: 1024 ** 2, GB: 1024 ** 3 }[match[2].toUpperCase()]);
}

function workspace(count) {
  const dir = realpathSync(mkdtempSync(join(tmpdir(), "fuyu-restricted-bench-")));
  const ids = [];
  for (let index = 0; index < count; index += 1) {
    const id = `@bench/hand${index}`;
    const root = join(dir, "packages", "@bench", `hand${index}`);
    mkdirSync(root, { recursive: true });
    mkdirSync(join(dir, "data", "@bench", `hand${index}`), { recursive: true });
    writeFileSync(join(root, "package.json"), JSON.stringify({ name: id, version: "1.0.0", type: "module", license: "MIT", repository: "github:bench/plugins", engines: { fuyu: ">=0.1.0" }, fuyu: { manifest: 1, displayName: { "zh-CN": id, en: id }, description: { "zh-CN": "测量用", en: "For measuring" }, icon: "icon.png", categories: ["utilities"], host: "host.mjs" } }));
    writeFileSync(join(root, "host.mjs"), "export function apply(ctx) {\n  ctx.setInterval(() => {}, 60_000);\n}\n");
    ids.push(id);
  }
  writeFileSync(join(dir, "plugins.yml"), ids.map((id) => `- id: "${id}"\n  source: manual\n`).join(""));
  return { dir, ids };
}

function start(args, env = {}) {
  const child = spawn(process.execPath, args, { stdio: ["pipe", "pipe", "ignore"], env: { ...process.env, ...env, ...(WINDOWS ? { UV_THREADPOOL_SIZE: "2" } : {}) } });
  const lines = createInterface({ input: child.stdout });
  const handlers = new Map();
  const pending = new Map();
  let nextId = 10;
  const ready = new Promise((resolve, reject) => {
    lines.on("line", (line) => {
      const message = JSON.parse(line);
      if (message.id !== undefined && message.method) {
        Promise.resolve(handlers.get(message.method)?.(message.params)).then(
          (result) => child.stdin.write(`${JSON.stringify({ jsonrpc: "2.0", id: message.id, result: result ?? null })}\n`),
          (err) => child.stdin.write(`${JSON.stringify({ jsonrpc: "2.0", id: message.id, error: { code: err?.code ?? "failed", message: String(err?.message ?? err) } })}\n`),
        );
        return;
      }
      if (message.id !== undefined && pending.has(message.id)) {
        const p = pending.get(message.id);
        pending.delete(message.id);
        p.resolve(message.result);
        return;
      }
      if (message.method === "ready") resolve(message.params);
    });
    child.once("exit", (code) => reject(new Error(`the host exited with ${code}`)));
  });
  const call = (method, params) =>
    new Promise((resolve) => {
      const id = nextId++;
      pending.set(id, { resolve });
      child.stdin.write(`${JSON.stringify({ jsonrpc: "2.0", id, method, params })}\n`);
    });
  return { child, ready, call, onRequest: (method, fn) => handlers.set(method, fn) };
}

async function round(dir, ids) {
  const id = ids[0];
  const main = start(["--disallow-code-generation-from-strings", HOST, "--dir", dir, "--tier", "main"]);
  await main.ready;
  const peer = await main.call("peer.issue", { plugin: id, transport: "rpc" });
  const ancestors = [];
  for (let at = dir; ; at = dirname(at)) {
    ancestors.push(join(at, "package.json"));
    if (dirname(at) === at) break;
  }
  const flags = [
    "--disallow-code-generation-from-strings",
    "--max-semi-space-size=2",
    "--max-old-space-size=96",
    "--permission",
    `--allow-fs-read=${REPO}`,
    `--allow-fs-read=${join(dir, "plugins.yml")}`,
    `--allow-fs-read=${join(dir, "packages", ...id.split("/"))}`,
    `--allow-fs-read=${join(dir, "data", ...id.split("/"))}`,
    `--allow-fs-write=${join(dir, "data", ...id.split("/"))}`,
    ...ancestors.map((file) => `--allow-fs-read=${file}`),
  ];
  const restricted = start([...flags, HOST, "--dir", dir, "--tier", "restricted", "--plugin", id, "--peer-rpc"], { FUYU_PLUGIN_PEER_TOKEN: peer.token });
  restricted.onRequest("peer.call", (p) => main.call("peer.rpc", { token: peer.token, method: p.method, params: p.params }));
  const up = await restricted.ready;
  await sleep(Number(values.idle) * 1000);
  const samples = [];
  for (let i = 0; i < 5; i += 1) {
    samples.push(memoryOf(restricted.child.pid));
    await sleep(1000);
  }
  restricted.child.kill();
  main.child.kill();
  await sleep(300);
  return { running: up.plugins.filter((plugin) => plugin.state === "running").length, bytes: median(samples) };
}

const { dir, ids } = workspace(Number(values.plugins));
const results = [];
try {
  for (let i = 0; i < Number(values.rounds); i += 1) results.push(await round(dir, ids));
} finally {
  rmSync(dir, { recursive: true, force: true });
}
const mb = (bytes) => Math.round((bytes / 1024 ** 2) * 10) / 10;
process.stdout.write(`${JSON.stringify({ node: process.versions.node, platform: process.platform, plugins: ids.length, running: results.map((result) => result.running), measure: WINDOWS ? "private-working-set" : "phys-footprint", mb: results.map((result) => mb(result.bytes)), medianMB: mb(median(results.map((result) => result.bytes))) })}\n`);
