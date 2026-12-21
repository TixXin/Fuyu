import { execFileSync, spawn } from "node:child_process";
import { mkdirSync, mkdtempSync, realpathSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join, parse } from "node:path";
import { createInterface } from "node:readline";
import { fileURLToPath } from "node:url";
import { startHost } from "../src/host/kernel.mjs";
import { defineService } from "../src/services.mjs";

const MAIN = fileURLToPath(new URL("../src/host/main.mjs", import.meta.url));
const REPO = realpathSync(fileURLToPath(new URL("../../..", import.meta.url)));
const WINDOWS = process.platform === "win32";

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

function makeManifest(name, extra = {}) {
  return JSON.stringify({
    name, version: "1.0.0", type: "module", license: "MIT", repository: "github:bench/plugins", engines: { fuyu: ">=0.5.0" },
    fuyu: { manifest: 1, displayName: { "zh-CN": name, en: name }, description: { "zh-CN": "基准", en: "Bench" }, icon: "icon.svg", categories: ["utilities"], host: "host.mjs", ...extra },
  });
}

async function measureWorkerPool(pluginCount) {
  const dir = realpathSync(mkdtempSync(join(tmpdir(), "fuyu-iso-bench-wp-")));
  try {
    const yml = [];
    for (let i = 0; i < pluginCount; i += 1) {
      const id = `@bench/wp${i}`;
      const pkgDir = join(dir, "packages", "@bench", `wp${i}`);
      mkdirSync(pkgDir, { recursive: true });
      writeFileSync(join(pkgDir, "icon.svg"), "<svg/>");
      writeFileSync(join(pkgDir, "package.json"), makeManifest(id, { provides: [`bench.wp${i}/v1`] }));
      writeFileSync(
        join(pkgDir, "host.mjs"),
        `import { defineService } from "@fuyu/plugin-base/services";\nconst svc = defineService("bench.wp${i}/v1", { methods: { ping: true }, events: {} });\nexport function apply(ctx) { ctx.services.provide(svc, { ping: ({ x }) => ({ x }) }); }\n`,
      );
      yml.push(`- id: "${id}"\n  source: market\n`);
    }
    writeFileSync(join(dir, "plugins.yml"), yml.length ? yml.join("") : "[]\n");
    const host = await startHost({ dir, tier: "main", memorySampling: false });
    await host.settle();
    if (pluginCount > 0) {
      const deadline = Date.now() + 10_000;
      while (Date.now() < deadline && host.status().filter((s) => s.state === "running").length < pluginCount) await sleep(25);
    }
    await sleep(1500);
    const mem = mb(memoryBytesOf(process.pid));
    let callUs = null;
    if (pluginCount > 0) {
      const svc = defineService("bench.wp0/v1", { methods: { ping: true }, events: {} });
      let client;
      await host.ctx.plugin({ name: "bench-caller", apply(ctx) { client = ctx.services.get(svc); } });
      for (let i = 0; i < 20; i += 1) await client.ping({ x: i });
      const samples = [];
      for (let i = 0; i < 200; i += 1) {
        const t0 = process.hrtime.bigint();
        await client.ping({ x: i });
        samples.push(Number(process.hrtime.bigint() - t0) / 1000);
      }
      callUs = Math.round(median(samples) * 10) / 10;
    }
    const workers = host.workerPool?.workerCount() ?? 0;
    await host.stop();
    return { plugins: pluginCount, workers, hostMB: mem, medianCallUs: callUs };
  } finally {
    rmSync(dir, { recursive: true, force: true });
  }
}

async function measureSubprocessTier(tier) {
  const dir = realpathSync(mkdtempSync(join(tmpdir(), `fuyu-iso-bench-${tier}-`)));
  try {
    const id = "@bench/sub";
    const pkgDir = join(dir, "packages", "@bench", "sub");
    const dataDir = join(dir, "data", "@bench", "sub");
    mkdirSync(pkgDir, { recursive: true });
    mkdirSync(dataDir, { recursive: true });
    writeFileSync(join(pkgDir, "icon.svg"), "<svg/>");
    writeFileSync(join(pkgDir, "package.json"), makeManifest(id, tier === "process" ? { isolation: "process" } : {}));
    writeFileSync(join(pkgDir, "host.mjs"), 'export const inject = ["clients"];\nexport function apply(ctx) { ctx.clients.handle("ping", ({ x }) => ({ x })); }\n');
    writeFileSync(join(dir, "plugins.yml"), `- id: "${id}"\n  source: ${tier === "restricted" ? "manual" : "market"}\n`);

    const spawnRpc = (nodeArgs, hostArgs, env = {}) => {
      const child = spawn(process.execPath, [...nodeArgs, MAIN, "--dir", dir, ...hostArgs], {
        stdio: ["pipe", "pipe", "ignore"],
        env: { ...process.env, ...(WINDOWS ? { UV_THREADPOOL_SIZE: "2" } : {}), ...env },
      });
      const handlers = new Map();
      const pending = new Map();
      const msgs = [];
      const waiters = [];
      let nextId = 1;
      createInterface({ input: child.stdout }).on("line", (line) => {
        const m = JSON.parse(line);
        if (m.id !== undefined && m.method) {
          Promise.resolve(handlers.get(m.method)?.(m.params)).then(
            (result) => child.stdin.write(`${JSON.stringify({ jsonrpc: "2.0", id: m.id, result: result ?? null })}\n`),
            (err) => child.stdin.write(`${JSON.stringify({ jsonrpc: "2.0", id: m.id, error: { code: err?.code ?? "failed", message: String(err?.message ?? err) } })}\n`),
          );
          return;
        }
        if (m.id !== undefined && pending.has(m.id)) {
          const p = pending.get(m.id);
          pending.delete(m.id);
          if (m.error) p.reject(new Error(m.error.message));
          else p.resolve(m.result);
          return;
        }
        msgs.push(m);
        for (const w of [...waiters]) if (w.fn(m)) waiters.splice(waiters.indexOf(w), 1)[0].res(m);
      });
      return {
        child,
        onRequest: (m, fn) => handlers.set(m, fn),
        notify: (method, params) => child.stdin.write(`${JSON.stringify({ jsonrpc: "2.0", method, params })}\n`),
        call: (method, params) => new Promise((resolve, reject) => {
          const cid = nextId++;
          pending.set(cid, { resolve, reject });
          child.stdin.write(`${JSON.stringify({ jsonrpc: "2.0", id: cid, method, params })}\n`);
        }),
        next: (fn) => {
          const f = msgs.find(fn);
          return f ? Promise.resolve(f) : new Promise((res) => waiters.push({ fn, res }));
        },
      };
    };

    const main = spawnRpc(["--disallow-code-generation-from-strings"], ["--tier", "main"]);
    await main.next((m) => m.method === "ready");
    const issueMethod = tier === "restricted" ? "peer.issue" : "isolated.issue";
    const issued = await main.call(issueMethod, { plugin: id, transport: "rpc" });

    const nodeFlags = ["--disallow-code-generation-from-strings", "--max-semi-space-size=2", `--max-old-space-size=${tier === "restricted" ? 96 : 192}`];
    if (tier === "restricted") {
      nodeFlags.push("--permission", `--allow-fs-read=${REPO}`, `--allow-fs-read=${join(dir, "plugins.yml")}`, `--allow-fs-read=${pkgDir}`, `--allow-fs-read=${dataDir}`, `--allow-fs-write=${dataDir}`);
      let cur = dir;
      for (;;) {
        nodeFlags.push(`--allow-fs-read=${join(cur, "package.json")}`);
        const p = parse(cur).dir;
        if (!p || p === cur) break;
        cur = p;
      }
    }
    const sub = spawnRpc(nodeFlags, ["--tier", tier, "--plugin", id, "--peer-rpc"], { FUYU_PLUGIN_PEER_TOKEN: issued.token });
    if (tier === "restricted") {
      sub.onRequest("peer.call", (p) => main.call("peer.rpc", { token: issued.token, method: p.method, params: p.params }));
    } else {
      sub.onRequest("isolated.call", (p) => main.call("isolated.rpc", { token: issued.token, method: p.method, params: p.params }));
    }
    await sub.next((m) => m.method === "ready");
    await sleep(1500);
    const childMB = mb(memoryBytesOf(sub.child.pid));
    sub.child.kill();
    main.child.kill();
    await sleep(200);
    return { tier, childMB };
  } finally {
    rmSync(dir, { recursive: true, force: true });
  }
}

async function measureOfficialSharedDomain(pluginCount, workerPoolOptions = {}) {
  const dir = realpathSync(mkdtempSync(join(tmpdir(), "fuyu-iso-bench-off-")));
  try {
    const yml = [];
    for (let i = 0; i < pluginCount; i += 1) {
      const id = `@fuyu/off${i}`;
      const pkgDir = join(dir, "packages", "@fuyu", `off${i}`);
      mkdirSync(pkgDir, { recursive: true });
      writeFileSync(join(pkgDir, "icon.svg"), "<svg/>");
      writeFileSync(join(pkgDir, "package.json"), makeManifest(id, { provides: [`fuyu.off${i}/v1`] }).replace("bench/plugins", "TixXin/fuyu-plugins"));
      writeFileSync(
        join(pkgDir, "host.mjs"),
        `import { defineService } from "@fuyu/plugin-base/services";\nconst svc = defineService("fuyu.off${i}/v1", { methods: { ping: true }, events: {} });\nexport function apply(ctx) { ctx.services.provide(svc, { ping: ({ x }) => ({ x }) }); }\n`,
      );
      yml.push(`- id: "${id}"\n  source: market\n  official: true\n`);
    }
    writeFileSync(join(dir, "plugins.yml"), yml.length ? yml.join("") : "[]\n");
    const host = await startHost({ dir, tier: "main", memorySampling: false, workerPoolOptions });
    await host.settle();
    if (pluginCount > 0) {
      const deadline = Date.now() + 10_000;
      while (Date.now() < deadline && host.status().filter((s) => s.state === "running").length < pluginCount) await sleep(25);
    }
    await sleep(1500);
    const mem = mb(memoryBytesOf(process.pid));
    const officialWorkers = host.workerPool?.workerCount("official") ?? 0;
    const thirdPartyWorkers = host.workerPool?.workerCount("third-party") ?? 0;
    await host.stop();
    return { plugins: pluginCount, officialWorkers, thirdPartyWorkers, hostMB: mem };
  } finally {
    rmSync(dir, { recursive: true, force: true });
  }
}

const wp0 = await measureWorkerPool(0);
const wp4 = await measureWorkerPool(8);
const officialShared18 = await measureOfficialSharedDomain(18);
const restricted = await measureSubprocessTier("restricted");
const isolated = await measureSubprocessTier("process");
process.stdout.write(`${JSON.stringify({ platform: process.platform, node: process.versions.node, measure: WINDOWS ? "private-working-set" : "phys-footprint", workerPool0: wp0, workerPool8: wp4, officialShared18, restrictedProcess: restricted, isolatedProcess: isolated })}\n`);
