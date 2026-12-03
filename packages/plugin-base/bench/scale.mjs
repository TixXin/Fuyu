import { execFileSync, spawn } from "node:child_process";
import { mkdirSync, mkdtempSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { createInterface } from "node:readline";
import { fileURLToPath } from "node:url";
import { parseArgs } from "node:util";

const HOST = fileURLToPath(new URL("../src/host/main.mjs", import.meta.url));
const WINDOWS = process.platform === "win32";

const { values } = parseArgs({
  options: {
    rounds: { type: "string", default: "5" },
    idle: { type: "string", default: "20" },
    counts: { type: "string", default: "0,20,100" },
    heavy: { type: "string", default: "20" },
    builtins: { type: "string" },
    audit: { type: "boolean", default: false },
    lazy: { type: "boolean", default: false },
    json: { type: "string" },
  },
});

function manifest(id, service, lazy) {
  return JSON.stringify({
    name: id,
    version: "1.0.0",
    type: "module",
    license: "MIT",
    repository: "github:bench/plugins",
    engines: { fuyu: ">=0.1.0" },
    fuyu: { manifest: 1, displayName: { "zh-CN": id, en: id }, description: { "zh-CN": "测量用", en: "For measuring" }, icon: "icon.png", categories: ["utilities"], host: "host.mjs", provides: [service], ...(lazy ? { activation: [`service:${service}`] } : {}) },
  });
}

function hostCode(index, busyMs) {
  return `import { defineService } from "@fuyu/plugin-base/services";
const definition = defineService("bench.p${index}/v1", { methods: { ping: true }, events: { tick: true } });
export const name = "p${index}";
export function apply(ctx) {
  const handle = ctx.services.provide(definition, { ping: () => "pong" });
  ctx.on("bench/poke", () => handle.emit("tick", null));
  ctx.setInterval(() => {}, 60_000);
  const end = performance.now() + ${busyMs};
  while (performance.now() < end) {}
}
`;
}

function workspace(count, busyMs, lazy) {
  const dir = mkdtempSync(join(tmpdir(), "fuyu-bench-"));
  const entries = [];
  for (let index = 0; index < count; index += 1) {
    const id = `@bench/p${index}`;
    const root = join(dir, "packages", "@bench", `p${index}`);
    mkdirSync(root, { recursive: true });
    writeFileSync(join(root, "package.json"), manifest(id, `bench.p${index}/v1`, lazy));
    writeFileSync(join(root, "host.mjs"), hostCode(index, busyMs));
    entries.push(`- id: "${id}"\n  source: market\n`);
  }
  writeFileSync(join(dir, "plugins.yml"), entries.length ? entries.join("") : "[]\n");
  return dir;
}

function memoryOf(pid) {
  if (WINDOWS) {
    const script = `(Get-CimInstance Win32_PerfRawData_PerfProc_Process -Filter "IDProcess=${pid}").WorkingSetPrivate`;
    return { privateWorkingSet: Number(execFileSync("powershell", ["-NoProfile", "-Command", script], { encoding: "utf8" }).trim()) };
  }
  const rss = Number(execFileSync("ps", ["-o", "rss=", "-p", String(pid)], { encoding: "utf8" }).trim()) * 1024;
  if (process.platform !== "darwin") return { rss };
  const text = execFileSync("footprint", ["-p", String(pid)], { encoding: "utf8" });
  const match = /Footprint:\s*([\d.]+)\s*(KB|MB|GB)/i.exec(text) ?? /phys_footprint:\s*([\d.]+)\s*(KB|MB|GB)/i.exec(text);
  const scale = { KB: 1024, MB: 1024 ** 2, GB: 1024 ** 3 };
  return { rss, footprint: match ? Math.round(Number(match[1]) * scale[match[2].toUpperCase()]) : null };
}

function cpuMsOf(pid) {
  if (WINDOWS) {
    const script = `[math]::Round((Get-Process -Id ${pid}).TotalProcessorTime.TotalMilliseconds)`;
    return Number(execFileSync("powershell", ["-NoProfile", "-Command", script], { encoding: "utf8" }).trim());
  }
  const text = execFileSync("ps", ["-o", "time=", "-p", String(pid)], { encoding: "utf8" }).trim();
  const parts = text.split(":").map(Number);
  const seconds = parts.reduce((total, part) => total * 60 + part, 0);
  return Math.round(seconds * 1000);
}

const sleep = (ms) => new Promise((resolve) => setTimeout(resolve, ms));
const median = (list) => {
  const sorted = list.filter((value) => typeof value === "number").sort((a, b) => a - b);
  return sorted.length ? sorted[Math.floor(sorted.length / 2)] : null;
};

async function once(dir, { idleMs, builtins, audit }) {
  const args = ["--disallow-code-generation-from-strings", "--max-semi-space-size=2", "--max-old-space-size=192", ...(audit ? ["--permission-audit"] : []), HOST, "--dir", dir, ...(builtins ? ["--builtins", builtins] : []), "--app-version", "9.9.9"];
  const started = performance.now();
  const child = spawn(process.execPath, args, { stdio: ["pipe", "pipe", "ignore"], env: { ...process.env, ...(WINDOWS ? { UV_THREADPOOL_SIZE: "2" } : {}) } });
  const lines = createInterface({ input: child.stdout });
  const pending = new Map();
  let readyAt = null;
  let next = 1;
  const ready = new Promise((resolve, reject) => {
    lines.on("line", (line) => {
      let message;
      try {
        message = JSON.parse(line);
      } catch {
        return;
      }
      if (message.method === "ready") {
        readyAt = performance.now();
        resolve();
      } else if (message.method === "fatal") reject(new Error(message.params?.message));
      else if (message.id && pending.has(message.id)) {
        pending.get(message.id)(message.result);
        pending.delete(message.id);
      } else if (message.id && message.method) child.stdin.write(`${JSON.stringify({ jsonrpc: "2.0", id: message.id, error: { code: -32601, message: "no Rust in the benchmark" } })}\n`);
    });
    child.once("exit", (code) => reject(new Error(`the host exited with ${code}`)));
  });
  const call = (method) =>
    new Promise((resolve) => {
      const id = next++;
      pending.set(id, resolve);
      child.stdin.write(`${JSON.stringify({ jsonrpc: "2.0", id, method })}\n`);
    });
  try {
    await ready;
    const readyCpuMs = cpuMsOf(child.pid);
    const status = await call("status");
    const running = status.filter((plugin) => plugin.state === "running").length;
    const applyMs = status.reduce((total, plugin) => total + (plugin.usage?.applyMs ?? 0), 0);
    await sleep(idleMs);
    const samples = [];
    for (let i = 0; i < 5; i += 1) {
      samples.push(memoryOf(child.pid));
      await sleep(2000);
    }
    const pick = (key) => median(samples.map((sample) => sample[key]));
    return { readyMs: Math.round(readyAt - started), readyCpuMs, running, applyMs: Math.round(applyMs * 10) / 10, rss: pick("rss"), footprint: pick("footprint"), privateWorkingSet: pick("privateWorkingSet") };
  } finally {
    child.kill();
    await sleep(300);
  }
}

const rounds = Number(values.rounds);
const idleMs = Number(values.idle) * 1000;
const counts = values.counts.split(",").map(Number);
const cases = [...counts.map((count) => ({ label: `${count} plugins`, count, busyMs: 0 })), ...(Number(values.heavy) > 0 ? [{ label: `${values.heavy} plugins, 50 ms apply each`, count: Number(values.heavy), busyMs: 50 }] : [])];
const dirs = cases.map((item) => workspace(item.count, item.busyMs, values.lazy));
const results = cases.map(() => []);
try {
  for (let round = 0; round < rounds; round += 1) {
    for (const [index, item] of cases.entries()) {
      const result = await once(dirs[index], { idleMs, builtins: values.builtins ?? null, audit: values.audit });
      results[index].push(result);
      process.stderr.write(`round ${round + 1} · ${item.label}: ${JSON.stringify(result)}\n`);
    }
  }
} finally {
  dirs.forEach((dir) => rmSync(dir, { recursive: true, force: true }));
}
const mb = (bytes) => (bytes === null ? null : Math.round((bytes / 1024 ** 2) * 10) / 10);
const summary = cases.map((item, index) => {
  const list = results[index];
  const of = (key) => list.map((result) => result[key]);
  return { case: item.label, node: process.versions.node, platform: process.platform, audit: values.audit, lazy: values.lazy, readyMs: { median: median(of("readyMs")), all: of("readyMs") }, readyCpuMs: { median: median(of("readyCpuMs")), all: of("readyCpuMs") }, applyMs: median(of("applyMs")), running: median(of("running")), rssMB: mb(median(of("rss"))), footprintMB: mb(median(of("footprint"))), privateWorkingSetMB: mb(median(of("privateWorkingSet"))) };
});
const text = `${JSON.stringify(summary, null, 2)}\n`;
if (values.json) writeFileSync(values.json, text);
process.stdout.write(text);
