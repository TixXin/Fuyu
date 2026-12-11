import { execFileSync, spawn } from "node:child_process";
import { writeFileSync } from "node:fs";
import { createInterface } from "node:readline";
import { fileURLToPath } from "node:url";
import { parseArgs } from "node:util";
import { monitorEventLoopDelay } from "node:perf_hooks";
import { isMainThread, parentPort, Worker, workerData } from "node:worker_threads";

const SELF = fileURLToPath(import.meta.url);
const KERNEL = new URL("../src/host/kernel.mjs", import.meta.url).href;
const SERVICES = new URL("../src/services.mjs", import.meta.url).href;
const WINDOWS = process.platform === "win32";
const sleep = (ms) => new Promise((resolve) => setTimeout(resolve, ms));
const median = (list) => {
  const sorted = list.filter((value) => typeof value === "number").sort((a, b) => a - b);
  return sorted.length ? sorted[Math.floor(sorted.length / 2)] : null;
};

async function workerMain() {
  const { index, load, role } = workerData;
  const { defineService } = await import(SERVICES);
  if (load === "kernel") await import(KERNEL);
  const definition = defineService(`bench.p${index}/v1`, { methods: { ping: true }, events: { tick: true } });
  const handlers = { ping: () => "pong" };
  setInterval(() => {}, 60_000);
  parentPort.on("message", (message) => {
    if (message.type === "call") parentPort.postMessage({ type: "result", id: message.id, result: handlers[message.method]?.() ?? null, service: definition.name });
    else if (message.type === "heartbeat") parentPort.postMessage({ type: "heartbeat", id: message.id });
  });
  parentPort.postMessage({ type: "ready" });
  if (role === "hog") {
    const kept = [];
    setInterval(() => {
      for (let i = 0; i < 50; i += 1) kept.push(new Array(100_000).fill(index));
    }, 5);
  }
  if (role === "spin") setTimeout(() => { for (;;) {} }, 200);
}

function startWorker(index, { load, quota, role = null }) {
  const resourceLimits = quota > 0 ? { maxOldGenerationSizeMb: quota, maxYoungGenerationSizeMb: 4, stackSizeMb: 1 } : undefined;
  const worker = new Worker(SELF, { workerData: { index, load, role }, resourceLimits });
  const pending = new Map();
  const state = { worker, index, exited: null, error: null, ready: null };
  state.ready = new Promise((resolve, reject) => {
    worker.on("message", (message) => {
      if (message.type === "ready") resolve();
      else if (pending.has(message.id)) {
        pending.get(message.id)(message);
        pending.delete(message.id);
      }
    });
    worker.once("error", (error) => {
      state.error = error.code ?? error.message;
      reject(error);
    });
    worker.once("exit", (code) => {
      state.exited = code;
      reject(new Error(`worker ${index} exited with ${code}`));
    });
  });
  state.ready.catch(() => {});
  let next = 1;
  state.send = (type, extra = {}, timeoutMs = 2000) =>
    new Promise((resolve) => {
      const id = next++;
      const timer = setTimeout(() => {
        pending.delete(id);
        resolve(null);
      }, timeoutMs);
      pending.set(id, (message) => {
        clearTimeout(timer);
        resolve(message);
      });
      worker.postMessage({ type, id, ...extra });
    });
  return state;
}

async function latencyOf(workers, calls) {
  const times = [];
  for (let i = 0; i < calls; i += 1) {
    const target = workers[i % workers.length];
    const started = process.hrtime.bigint();
    await target.send("call", { method: "ping" });
    times.push(Number(process.hrtime.bigint() - started) / 1000);
  }
  const local = [];
  const handlers = { ping: () => "pong" };
  for (let i = 0; i < calls; i += 1) {
    const started = process.hrtime.bigint();
    await Promise.resolve(handlers.ping());
    local.push(Number(process.hrtime.bigint() - started) / 1000);
  }
  return { workerCallUs: Math.round(median(times) * 10) / 10, inProcessCallUs: Math.round(median(local) * 100) / 100 };
}

async function childMain(options) {
  const write = (value) => process.stdout.write(`${JSON.stringify(value)}\n`);
  const count = Number(options.count);
  const quota = Number(options.quota);
  const started = performance.now();
  const workers = Array.from({ length: count }, (_, index) => startWorker(index, { load: options.load, quota }));
  await Promise.all(workers.map((item) => item.ready));
  write({ type: "ready", readyMs: Math.round(performance.now() - started) });
  const input = createInterface({ input: process.stdin });
  for await (const line of input) {
    const command = JSON.parse(line);
    if (command.type === "latency") write({ type: "latency", ...(count ? await latencyOf(workers, 2000) : {}) });
    else if (command.type === "scenario") write({ type: "scenario", ...(await scenario(command.name, workers, options)) });
    else if (command.type === "quit") break;
  }
  await Promise.all(workers.map((item) => item.worker.terminate()));
  process.exit(0);
}

async function othersAnswer(workers, skip) {
  const answers = await Promise.all(workers.filter((item) => item !== skip).map((item) => item.send("call", { method: "ping" }, 1000)));
  return answers.filter((answer) => answer?.result === "pong").length;
}

async function scenario(name, workers, options) {
  const quota = Number(options.quota);
  const delay = monitorEventLoopDelay({ resolution: 10 });
  delay.enable();
  const bad = startWorker(workers.length, { load: options.load, quota, role: name });
  await bad.ready;
  const started = performance.now();
  let caughtMs = null;
  let killedBy = null;
  if (name === "hog") {
    await new Promise((resolve) => bad.worker.once("exit", resolve));
    caughtMs = Math.round(performance.now() - started);
    killedBy = bad.error;
  } else {
    for (;;) {
      await sleep(250);
      const beat = await bad.send("heartbeat", {}, 500);
      if (!beat) break;
    }
    await bad.worker.terminate();
    caughtMs = Math.round(performance.now() - started);
    killedBy = "watchdog";
  }
  delay.disable();
  const healthy = await othersAnswer(workers, bad);
  return { scenario: name, caughtMs, killedBy, othersAnswering: `${healthy}/${workers.length}`, hostLoopDelayMaxMs: Math.round(delay.max / 1e6), hostRssMB: Math.round(process.memoryUsage().rss / 1048576) };
}

function memoryOf(pid) {
  if (WINDOWS) {
    const script = `(Get-CimInstance Win32_PerfRawData_PerfProc_Process -Filter "IDProcess=${pid}").WorkingSetPrivate`;
    return { privateWorkingSet: Number(execFileSync("powershell", ["-NoProfile", "-Command", script], { encoding: "utf8" }).trim()) };
  }
  if (process.platform !== "darwin") return { rss: Number(execFileSync("ps", ["-o", "rss=", "-p", String(pid)], { encoding: "utf8" }).trim()) * 1024 };
  const text = execFileSync("footprint", ["-p", String(pid)], { encoding: "utf8" });
  const match = /Footprint:\s*([\d.]+)\s*(KB|MB|GB)/i.exec(text) ?? /phys_footprint:\s*([\d.]+)\s*(KB|MB|GB)/i.exec(text);
  const scale = { KB: 1024, MB: 1024 ** 2, GB: 1024 ** 3 };
  return { footprint: match ? Math.round(Number(match[1]) * scale[match[2].toUpperCase()]) : null };
}

function cpuMsOf(pid) {
  if (WINDOWS) {
    const script = `[math]::Round((Get-Process -Id ${pid}).TotalProcessorTime.TotalMilliseconds)`;
    return Number(execFileSync("powershell", ["-NoProfile", "-Command", script], { encoding: "utf8" }).trim());
  }
  const parts = execFileSync("ps", ["-o", "time=", "-p", String(pid)], { encoding: "utf8" }).trim().split(":").map(Number);
  return Math.round(parts.reduce((total, part) => total * 60 + part, 0) * 1000);
}

async function once({ count, load, quota, idleMs, scenarios }) {
  const args = ["--max-semi-space-size=2", "--max-old-space-size=192", SELF, "--child", "--count", String(count), "--load", load, "--quota", String(quota)];
  const started = performance.now();
  const child = spawn(process.execPath, args, { stdio: ["pipe", "pipe", "inherit"], env: { ...process.env, ...(WINDOWS ? { UV_THREADPOOL_SIZE: "2" } : {}) } });
  const lines = createInterface({ input: child.stdout })[Symbol.asyncIterator]();
  const next = async () => JSON.parse((await lines.next()).value);
  try {
    const ready = await next();
    const readyWallMs = Math.round(performance.now() - started);
    const readyCpuMs = cpuMsOf(child.pid);
    await sleep(idleMs);
    const samples = [];
    for (let i = 0; i < 5; i += 1) {
      samples.push(memoryOf(child.pid));
      await sleep(2000);
    }
    child.stdin.write(`${JSON.stringify({ type: "latency" })}\n`);
    const latency = await next();
    const results = [];
    for (const name of scenarios) {
      child.stdin.write(`${JSON.stringify({ type: "scenario", name })}\n`);
      results.push(await next());
    }
    child.stdin.write(`${JSON.stringify({ type: "quit" })}\n`);
    const pick = (key) => median(samples.map((sample) => sample[key] ?? null));
    return { readyMs: ready.readyMs, readyWallMs, readyCpuMs, footprint: pick("footprint"), privateWorkingSet: pick("privateWorkingSet"), rss: pick("rss"), workerCallUs: latency.workerCallUs ?? null, inProcessCallUs: latency.inProcessCallUs ?? null, scenarios: results };
  } finally {
    child.kill();
    await sleep(300);
  }
}

async function benchMain() {
  const { values } = parseArgs({
    options: {
      rounds: { type: "string", default: "5" },
      idle: { type: "string", default: "20" },
      counts: { type: "string", default: "0,20,100" },
      load: { type: "string", default: "plugin" },
      quota: { type: "string", default: "32" },
      scenarios: { type: "string", default: "hog,spin" },
      json: { type: "string" },
    },
  });
  const counts = values.counts.split(",").map(Number);
  const scenarios = values.scenarios ? values.scenarios.split(",") : [];
  const results = counts.map(() => []);
  for (let round = 0; round < Number(values.rounds); round += 1) {
    for (const [index, count] of counts.entries()) {
      const result = await once({ count, load: values.load, quota: Number(values.quota), idleMs: Number(values.idle) * 1000, scenarios: count === Math.max(...counts) && round === 0 ? scenarios : [] });
      results[index].push(result);
      process.stderr.write(`round ${round + 1} · ${count} workers: ${JSON.stringify(result)}\n`);
    }
  }
  const mb = (bytes) => (bytes === null ? null : Math.round((bytes / 1024 ** 2) * 10) / 10);
  const summary = counts.map((count, index) => {
    const list = results[index];
    const of = (key) => list.map((result) => result[key]);
    return { case: `${count} workers`, load: values.load, quotaMB: Number(values.quota), node: process.versions.node, platform: process.platform, readyMs: { median: median(of("readyMs")), all: of("readyMs") }, readyWallMs: median(of("readyWallMs")), readyCpuMs: { median: median(of("readyCpuMs")), all: of("readyCpuMs") }, footprintMB: mb(median(of("footprint"))), privateWorkingSetMB: mb(median(of("privateWorkingSet"))), rssMB: mb(median(of("rss"))), workerCallUs: median(of("workerCallUs")), inProcessCallUs: median(of("inProcessCallUs")), scenarios: list.flatMap((result) => result.scenarios) };
  });
  const text = `${JSON.stringify(summary, null, 2)}\n`;
  if (values.json) writeFileSync(values.json, text);
  process.stdout.write(text);
}

if (!isMainThread) await workerMain();
else if (process.argv.includes("--child")) {
  const { values } = parseArgs({ options: { child: { type: "boolean" }, count: { type: "string" }, load: { type: "string" }, quota: { type: "string" } } });
  await childMain(values);
} else await benchMain();
