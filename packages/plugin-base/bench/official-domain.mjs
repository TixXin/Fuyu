import { execFileSync, spawn } from "node:child_process";
import { mkdirSync, mkdtempSync, readFileSync, readdirSync, realpathSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { createInterface } from "node:readline";
import { fileURLToPath } from "node:url";
import { parseArgs } from "node:util";
import { installPackage, pack } from "../../plugin-cli/src/index.mjs";

const MAIN = fileURLToPath(new URL("../src/host/main.mjs", import.meta.url));
const REPO = realpathSync(fileURLToPath(new URL("../../..", import.meta.url)));
const BUILTINS = join(REPO, "src", "desktop", "ui", "features");
const OFFICIAL_ROOT = join(REPO, "plugins", "v3", "official");
const WINDOWS = process.platform === "win32";

const { values } = parseArgs({
  options: {
    rounds: { type: "string", default: "3" },
    queries: { type: "string", default: "30" },
  },
});

const ROUNDS = Math.max(1, Number(values.rounds) || 3);
const QUERIES = Math.max(1, Number(values.queries) || 30);

function memoryBytesOf(pid) {
  if (WINDOWS) {
    const script = `(Get-CimInstance Win32_PerfRawData_PerfProc_Process -Filter "IDProcess=${pid}").WorkingSetPrivate`;
    return Number(execFileSync("powershell", ["-NoProfile", "-Command", script], { encoding: "utf8" }).trim());
  }
  const text = execFileSync("footprint", ["-p", String(pid)], { encoding: "utf8" });
  const match = /Footprint:\s*([\d.]+)\s*(KB|MB|GB)/i.exec(text) ?? /phys_footprint:\s*([\d.]+)\s*(KB|MB|GB)/i.exec(text);
  return Math.round(Number(match[1]) * { KB: 1024, MB: 1024 ** 2, GB: 1024 ** 3 }[match[2].toUpperCase()]);
}

const mb = (bytes) => Math.round((bytes / 1024 ** 2) * 10) / 10;
const median = (arr) => [...arr].sort((a, b) => a - b)[Math.floor(arr.length / 2)];
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));

async function sampleProcessMb(pid, count = 5) {
  const samples = [];
  for (let i = 0; i < count; i += 1) {
    samples.push(mb(memoryBytesOf(pid)));
    if (i + 1 < count) await sleep(200);
  }
  return median(samples);
}

function discoverOfficialMarketNames() {
  return readdirSync(OFFICIAL_ROOT, { withFileTypes: true })
    .filter((d) => d.isDirectory())
    .map((d) => d.name)
    .filter((name) => {
      const pkg = JSON.parse(readFileSync(join(OFFICIAL_ROOT, name, "package.json"), "utf8"));
      return pkg.private !== true && !(Array.isArray(pkg.fuyu?.experimental) && pkg.fuyu.experimental.length > 0);
    })
    .sort();
}

async function packOfficialAll(scratch, names) {
  const queue = [...names];
  const packed = [];
  const workers = Array.from({ length: Math.min(4, queue.length) }, async () => {
    while (queue.length > 0) {
      const name = queue.shift();
      const res = await pack(join(OFFICIAL_ROOT, name), {
        official: true,
        allowExperimental: false,
        outDir: join(scratch, "built", name),
        packDir: join(scratch, "packed"),
      });
      packed.push({ name, file: res.file, sha256: res.sha256 });
    }
  });
  await Promise.all(workers);
  return packed.sort((a, b) => a.name.localeCompare(b.name));
}

function spawnMainHost(dataDir, env = {}) {
  const nodeFlags = ["--disallow-code-generation-from-strings", "--max-semi-space-size=2", "--max-old-space-size=192"];
  const hostArgs = ["--dir", dataDir, "--tier", "main", "--builtins", BUILTINS, "--app-version", "0.5.0"];
  const child = spawn(process.execPath, [...nodeFlags, MAIN, ...hostArgs], {
    stdio: ["pipe", "pipe", "pipe"],
    env: { ...process.env, ...(WINDOWS ? { UV_THREADPOOL_SIZE: "2" } : {}), ...env },
  });
  let errText = "";
  child.stderr.on("data", (c) => {
    errText += String(c);
  });
  const pending = new Map();
  const msgs = [];
  const waiters = [];
  let nextId = 1;
  child.on("exit", (code, sig) => {
    const logs = JSON.stringify(msgs.filter((m) => m.method === "log" || m.method === "fatal").slice(-5));
    const err = new Error(`host exited (${code ?? sig}): ${errText.slice(-500)} | msgs: ${logs}`);
    for (const entry of pending.values()) entry.reject(err);
    pending.clear();
    for (const w of waiters.splice(0)) w.rej(err);
  });
  createInterface({ input: child.stdout }).on("line", (line) => {
    let m;
    try {
      m = JSON.parse(line);
    } catch {
      return;
    }
    if (m.id !== undefined && m.method) {
      const answer =
        m.method === "translator.engines"
          ? { engines: [] }
          : m.method === "pluginKernel.secretList" || m.method === "pluginKernel.secretListMigrated"
            ? { names: [] }
            : {};
      child.stdin.write(`${JSON.stringify({ jsonrpc: "2.0", id: m.id, result: answer })}\n`);
      return;
    }
    if (m.id !== undefined && pending.has(m.id)) {
      const entry = pending.get(m.id);
      pending.delete(m.id);
      if (m.error) entry.reject(new Error(m.error.message ?? "rpc error"));
      else entry.resolve(m.result);
      return;
    }
    msgs.push(m);
    for (const w of [...waiters]) {
      if (w.fn(m)) waiters.splice(waiters.indexOf(w), 1)[0].res(m);
    }
  });
  return {
    child,
    call: (method, params) =>
      new Promise((resolve, reject) => {
        const id = nextId++;
        pending.set(id, { resolve, reject });
        child.stdin.write(`${JSON.stringify({ jsonrpc: "2.0", id, method, params })}\n`);
      }),
    next: (fn) => {
      const hit = msgs.find(fn);
      return hit ? Promise.resolve(hit) : new Promise((res, rej) => waiters.push({ fn, res, rej }));
    },
    stop: async () => {
      try {
        child.kill();
      } catch {}
      await sleep(150);
    },
  };
}

async function runWorkload(rpc, iterations) {
  for (let i = 0; i < iterations; i += 1) {
    await rpc.call("service.call", {
      service: "search/v1",
      method: "query",
      params: { seq: i + 1, text: `${12 + i} * 7 + 3`, source: null, locale: "zh-CN" },
    });
    await rpc.call("service.call", {
      service: "translator/v1",
      method: "translate",
      params: { text: i % 2 === 0 ? "hello" : "world", engine: "ecdict", direction: "en-zh" },
    }).catch(() => null);
  }
}

async function measureScenario({ dataDir, env = {}, withLoad = false }) {
  const idleRounds = [];
  const loadedRounds = [];
  let runningMarket = 0;
  let dormantMarket = 0;
  for (let r = 0; r < ROUNDS; r += 1) {
    const proc = spawnMainHost(dataDir, env);
    try {
      await proc.next((m) => m.method === "ready");
      await sleep(1500);
      const statuses = await proc.call("status", {});
      const market = statuses.filter((s) => s.source === "market");
      runningMarket = market.filter((s) => s.state === "running").length;
      dormantMarket = market.filter((s) => s.state === "dormant").length;
      idleRounds.push(await sampleProcessMb(proc.child.pid));
      if (withLoad) {
        await runWorkload(proc, QUERIES);
        await sleep(800);
        loadedRounds.push(await sampleProcessMb(proc.child.pid));
      }
    } finally {
      await proc.stop();
    }
  }
  return {
    runningMarket,
    dormantMarket,
    idleRoundsMB: idleRounds,
    idleMedianMB: median(idleRounds),
    ...(withLoad ? { loadedRoundsMB: loadedRounds, loadedMedianMB: median(loadedRounds) } : {}),
  };
}

const scratch = realpathSync(mkdtempSync(join(tmpdir(), "fuyu-official-domain-bench-")));
try {
  const emptyDir = join(scratch, "data-empty");
  mkdirSync(emptyDir, { recursive: true });
  writeFileSync(join(emptyDir, "plugins.yml"), "[]\n");

  const fullDir = join(scratch, "data-full");
  mkdirSync(fullDir, { recursive: true });
  writeFileSync(join(fullDir, "plugins.yml"), "[]\n");
  const names = discoverOfficialMarketNames();
  const packed = await packOfficialAll(scratch, names);
  for (const item of packed) {
    installPackage(item.file, { dir: fullDir, source: "market", official: true, expectedSha256: item.sha256 });
  }

  const builtinsOnly = await measureScenario({ dataDir: emptyDir });
  const mainHostSameHeap = await measureScenario({ dataDir: fullDir, env: { FUYU_PLUGIN_WORKER_POOL: "0" } });
  const sharedOfficialWorker = await measureScenario({ dataDir: fullDir, withLoad: true });

  process.stdout.write(
    `${JSON.stringify({
      platform: process.platform,
      node: process.versions.node,
      measure: WINDOWS ? "private-working-set" : "phys-footprint",
      rounds: ROUNDS,
      queriesPerRound: QUERIES,
      officialPackagesInstalled: packed.length,
      builtinsOnly,
      mainHostSameHeap,
      sharedOfficialWorker,
    })}\n`,
  );
} finally {
  rmSync(scratch, { recursive: true, force: true });
}
