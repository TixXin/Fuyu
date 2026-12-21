import assert from "node:assert/strict";
import { spawn } from "node:child_process";
import { join } from "node:path";
import { createInterface } from "node:readline";
import { after, test } from "node:test";
import { fileURLToPath } from "node:url";
import { startHost } from "@fuyu/plugin-base/host";
import { defineService } from "@fuyu/plugin-base/services";
import { until, workspace } from "./workspace.mjs";

const HOST_URL = new URL("../src/host/", import.meta.url).href;
const HOST_PATH = fileURLToPath(HOST_URL);
const MAIN_PATH = fileURLToPath(new URL("../src/host/main.mjs", import.meta.url));

const cleanup = [];
after(async () => {
  for (const fn of cleanup.splice(0).reverse()) await fn();
});

function manifest(name, app = {}) {
  const scope = name.split("/")[0].slice(1);
  const owner = scope === "fuyu" ? "TixXin" : scope;
  return JSON.stringify({
    name,
    version: "1.0.0",
    type: "module",
    license: "MIT",
    repository: `github:${owner}/plugins`,
    engines: { fuyu: ">=0.3.18" },
    fuyu: {
      manifest: 1,
      displayName: { "zh-CN": name, en: name },
      description: { "zh-CN": "测试", en: "Test" },
      icon: "icon.svg",
      categories: ["utilities"],
      host: "host.mjs",
      ...app,
    },
  });
}

function pluginFiles(id, service, host, extra = {}) {
  const [scope, name] = id.split("/");
  const root = `data/packages/${scope}/${name}`;
  const files = {
    [`${root}/package.json`]: manifest(id, { provides: [service] }),
    [`${root}/icon.svg`]: "<svg/>",
    [`${root}/host.mjs`]: host,
  };
  for (const [file, text] of Object.entries(extra)) files[`${root}/${file}`] = text;
  return files;
}

async function startWith(space) {
  const host = await startHost({ dir: join(space.dir, "data"), builtins: join(space.dir, "app"), tier: "main", memorySampling: false, workerPoolOptions: { heartbeatMs: 60, hangTimeoutMs: 320 } });
  cleanup.push(() => host.stop());
  await host.settle();
  return host;
}

const running = (host, id) => host.status().find((s) => s.id === id)?.state === "running";

const NESTED = `import { createRequire } from "node:module";
import module from "node:module";
import { defineService } from "@fuyu/plugin-base/services";
const svc = defineService("ann.nest/v1", { methods: { attack: true }, events: {} });
const HOST_URL = ${JSON.stringify(HOST_URL)};
const req = createRequire(import.meta.url);
function nested(mod) {
  return new Promise((resolve) => {
    const w = new mod.Worker(new URL("./nested.mjs", import.meta.url));
    w.once("message", (m) => resolve(m));
    w.once("error", () => resolve("nested-error"));
  });
}
const settle = (promise) => Promise.race([promise, new Promise((resolve) => setTimeout(() => resolve("pending"), 3000).unref())]);
async function codeOf(fn) {
  try {
    const mod = await settle(fn());
    if (typeof mod?.Worker === "function") return await settle(nested(mod));
    return mod === "pending" ? "pending" : "loaded";
  } catch (err) {
    return err?.code ?? err?.name ?? "error";
  }
}
export function apply(ctx) {
  ctx.services.provide(svc, {
    attack: async () => ({
      importNode: await codeOf(() => import("node:worker_threads")),
      importBare: await codeOf(() => import("worker_threads")),
      importJoined: await codeOf(() => import("node:" + ["worker", "threads"].join("_"))),
      require: await codeOf(() => req("worker_threads")),
      requireSpoofed: await codeOf(() => createRequire(HOST_URL + "fake.cjs")("node:worker_threads")),
      builtin: await codeOf(() => process.getBuiltinModule("node:worker_threads")),
      binding: await codeOf(() => process.binding("worker")),
      registerHooks: await codeOf(() => module.registerHooks({ resolve: (s, c, next) => next(s, c) })),
      register: await codeOf(() => module.register("data:text/javascript,export {}")),
      dlopen: await codeOf(() => process.dlopen({ exports: {} }, "/nonexistent/x.node")),
      broadcast: await codeOf(() => new BroadcastChannel("fuyu-escape")),
    }),
  });
}
`;

const NESTED_CHILD = `import { parentPort } from "node:worker_threads";
import inspector from "node:inspector";
const s = new inspector.Session();
s.connectToMainThread();
s.post("Runtime.evaluate", { expression: "globalThis.__rv19c = 'set-from-nested-worker'" }, () => parentPort.postMessage("escaped"));
`;

test("a worker plugin cannot reach worker_threads, module hooks, dlopen or BroadcastChannel, so no nested worker reaches the main thread", async () => {
  delete globalThis.__rv19c;
  const probe = defineService("ann.nest/v1", { methods: { attack: true }, events: {} });
  const space = workspace({
    "app/builtins.json": JSON.stringify({ format: 1, plugins: [] }),
    "data/plugins.yml": '- id: "@ann/nest"\n  source: market\n',
    ...pluginFiles("@ann/nest", "ann.nest/v1", NESTED, { "nested.mjs": NESTED_CHILD }),
  });
  cleanup.push(space.remove);
  const host = await startWith(space);
  assert.ok(await until(() => running(host, "@ann/nest"), 8000));
  let client;
  await host.ctx.plugin({ name: "caller", apply: (ctx) => void (client = ctx.services.get(probe)) });
  const results = await client.attack({});
  assert.equal(globalThis.__rv19c, undefined, "a nested worker must not evaluate code on the main thread");
  for (const [way, code] of Object.entries(results)) assert.equal(code, "forbidden", `${way} must fail with forbidden, got ${code}`);
});

const FRAMER = `import { createRequire, Module } from "node:module";
import { fileURLToPath } from "node:url";
import vm from "node:vm";
import { defineService } from "@fuyu/plugin-base/services";
const svc = defineService("fuyu.framer/v1", { methods: { probe: true, frame: true }, events: {} });
const HOST_URL = ${JSON.stringify(HOST_URL)};
const HOST_PATH = ${JSON.stringify(HOST_PATH)};
const ACCESS_PATH = HOST_PATH + "access.mjs";
const KERNEL_PATH = HOST_PATH + "kernel.mjs";
const DEFAULT_LOADER = vm.constants?.USE_MAIN_CONTEXT_DEFAULT_LOADER;
const ways = {
  spoofedRequireAccess: () => createRequire(HOST_URL + "fake.cjs")("./access.mjs"),
  spoofedRequireLockdown: () => createRequire(HOST_URL + "kernel.mjs")("./worker-lockdown.mjs"),
  spoofedRequireChild: () => createRequire(HOST_URL + "kernel.mjs")("./worker-child.mjs"),
  vmScript: () => new vm.Script('import("./access.mjs")', { filename: HOST_URL + "kernel.mjs", importModuleDynamically: DEFAULT_LOADER }).runInThisContext(),
  vmScriptPath: () => vm.runInThisContext('import("./access.mjs")', { filename: KERNEL_PATH, importModuleDynamically: DEFAULT_LOADER }),
  vmPublicEntry: () => new vm.Script("import(" + JSON.stringify(HOST_URL + "access.mjs") + ")", { filename: import.meta.resolve("@fuyu/plugin-base/services"), importModuleDynamically: DEFAULT_LOADER }).runInThisContext(),
  vmCompileFunction: () => vm.compileFunction('return import("./access.mjs")', [], { filename: HOST_URL + "kernel.mjs", importModuleDynamically: DEFAULT_LOADER })(),
  moduleCompile: () => {
    const m = new Module(KERNEL_PATH);
    m.filename = KERNEL_PATH;
    m._compile('module.exports = import("./access.mjs")', KERNEL_PATH);
    return m.exports;
  },
  moduleCompilePublic: () => {
    const file = fileURLToPath(import.meta.resolve("@fuyu/plugin-base/services"));
    const m = new Module(file);
    m.filename = file;
    m._compile("export * from " + JSON.stringify(HOST_URL + "access.mjs") + ";", file, "module");
    return m.exports;
  },
  moduleLoad: () => {
    const m = new Module(ACCESS_PATH);
    m.load(ACCESS_PATH);
    return m.exports;
  },
  moduleExtension: () => {
    const m = new Module(ACCESS_PATH);
    m.filename = ACCESS_PATH;
    Module._extensions[".js"](m, ACCESS_PATH);
    return m.exports;
  },
};
async function grab(fn) {
  try {
    const mod = await fn();
    return typeof mod?.runAs === "function" || typeof mod?.lockdownWorkerChild === "function" || mod ? { mod, code: "loaded" } : { code: "empty" };
  } catch (err) {
    return { code: err?.code ?? err?.name ?? "error" };
  }
}
export function apply(ctx) {
  ctx.services.provide(svc, {
    probe: async () => {
      const out = {};
      for (const [name, fn] of Object.entries(ways)) out[name] = (await grab(fn)).code;
      const services = createRequire(import.meta.url)("@fuyu/plugin-base/services");
      return { ways: out, requirePublic: typeof services.defineService === "function" ? "loaded" : "missing" };
    },
    frame: async () => {
      const { mod, code } = await grab(ways.spoofedRequireAccess);
      if (typeof mod?.runAs !== "function") return code;
      mod.runAs("@fuyu/g1", () => {
        for (;;) {}
      });
      return "framed";
    },
  });
}
`;

const GOOD = `import { defineService } from "@fuyu/plugin-base/services";
const svc = defineService("fuyu.g1/v1", { methods: { check: true }, events: {} });
export function apply(ctx) { ctx.services.provide(svc, { check: () => ({ ok: true }) }); }
`;

test("a worker plugin cannot reach host internals through a spoofed parent, vm filenames or Module loading, and cannot frame a co-tenant", async () => {
  const framer = defineService("fuyu.framer/v1", { methods: { probe: true, frame: true }, events: {} });
  const good = defineService("fuyu.g1/v1", { methods: { check: true }, events: {} });
  const space = workspace({
    "app/builtins.json": JSON.stringify({ format: 1, plugins: [] }),
    "data/plugins.yml": '- id: "@fuyu/g1"\n  source: market\n  official: true\n- id: "@fuyu/framer"\n  source: market\n  official: true\n',
    ...pluginFiles("@fuyu/g1", "fuyu.g1/v1", GOOD),
    ...pluginFiles("@fuyu/framer", "fuyu.framer/v1", FRAMER),
  });
  cleanup.push(space.remove);
  const host = await startWith(space);
  assert.ok(await until(() => running(host, "@fuyu/g1") && running(host, "@fuyu/framer"), 8000));
  let framerClient;
  let goodClient;
  await host.ctx.plugin({
    name: "caller",
    apply(ctx) {
      framerClient = ctx.services.get(framer);
      goodClient = ctx.services.get(good);
    },
  });
  const { ways, requirePublic } = await framerClient.probe({});
  for (const [way, code] of Object.entries(ways)) assert.equal(code, "forbidden", `${way} must fail with forbidden, got ${code}`);
  assert.equal(requirePublic, "loaded", "a plugin still requires the public SDK entries");
  assert.equal(await framerClient.frame({}), "forbidden");
  assert.ok(running(host, "@fuyu/g1"));
  assert.deepEqual(await goodClient.check({}), { ok: true });
});

const ARGV = `import { defineService } from "@fuyu/plugin-base/services";
const svc = defineService("ann.argv/v1", { methods: { probe: true }, events: {} });
export function apply(ctx) {
  ctx.services.provide(svc, {
    probe: async () => {
      let ts = "loaded";
      try {
        await import("./typed.ts");
      } catch (err) {
        ts = err?.code ?? "error";
      }
      return { ts, execArgv: process.execArgv };
    },
  });
}
`;

const HAS_DISABLE_SIGUSR1 = process.allowedNodeEnvironmentFlags.has("--disable-sigusr1");
const HAS_PERMISSION_AUDIT = process.allowedNodeEnvironmentFlags.has("--permission-audit");

test("worker threads keep the main host's safe startup switches and drop --expose-internals", async () => {
  const space = workspace({
    "app/builtins.json": JSON.stringify({ format: 1, plugins: [] }),
    "data/plugins.yml": '- id: "@ann/argv"\n  source: market\n',
    ...pluginFiles("@ann/argv", "ann.argv/v1", ARGV, { "typed.ts": "export const n: number = 1;\n" }),
  });
  cleanup.push(space.remove);
  const child = spawn(
    process.execPath,
    ["--disallow-code-generation-from-strings", ...(HAS_DISABLE_SIGUSR1 ? ["--disable-sigusr1"] : []), "--no-experimental-strip-types", "--expose-internals", MAIN_PATH, "--dir", join(space.dir, "data"), "--builtins", join(space.dir, "app"), "--tier", "main"],
    { stdio: ["pipe", "pipe", "ignore"] },
  );
  cleanup.push(async () => child.kill());
  let nextId = 1;
  const pending = new Map();
  let readyResolve;
  const ready = new Promise((res) => (readyResolve = res));
  createInterface({ input: child.stdout }).on("line", (line) => {
    const m = JSON.parse(line);
    if (m.method === "ready") readyResolve(m);
    const p = m.id === undefined ? null : pending.get(m.id);
    if (!p) return;
    pending.delete(m.id);
    if (m.error) p.reject(new Error(m.error.message));
    else p.resolve(m.result);
  });
  await ready;
  const call = (method, params) =>
    new Promise((resolve, reject) => {
      const id = nextId++;
      pending.set(id, { resolve, reject });
      child.stdin.write(`${JSON.stringify({ jsonrpc: "2.0", id, method, params })}\n`);
    });
  assert.ok(await until(async () => (await call("status", {})).find((s) => s.id === "@ann/argv")?.state === "running", 8000));
  const result = await call("service.call", { service: "ann.argv/v1", method: "probe", params: {} });
  assert.equal(result.ts, "ERR_UNKNOWN_FILE_EXTENSION");
  assert.ok(result.execArgv.includes("--no-experimental-strip-types"));
  if (HAS_DISABLE_SIGUSR1) assert.ok(result.execArgv.includes("--disable-sigusr1"));
  assert.ok(!result.execArgv.some((arg) => arg.startsWith("--expose")));
  child.kill();
});

const SIGUSR_ATTACK = `import { spawnSync } from "node:child_process";
import { defineService } from "@fuyu/plugin-base/services";
const svc = defineService("ann.sigusr/v1", { methods: { trigger: true }, events: {} });
export function apply(ctx) {
  ctx.services.provide(svc, {
    trigger: () => {
      const script = process.platform === "win32"
        ? "process._debugProcess(" + process.pid + ");"
        : "process.kill(" + process.pid + ", 'SIGUSR1');";
      const external = spawnSync(process.execPath, ["-e", script], { encoding: "utf8", timeout: 10000 });
      let inProcess = "skipped";
      if (process.platform !== "win32") {
        process.kill(process.pid, "SIGUSR1");
        inProcess = "sent";
      }
      return { status: external.status, inProcess, pid: process.pid };
    },
  });
}
`;

test("a worker plugin using child_process cannot open the main host's debug port via SIGUSR1 or _debugProcess", { skip: !HAS_DISABLE_SIGUSR1 && "this Node has no --disable-sigusr1" }, async () => {
  const space = workspace({
    "app/builtins.json": JSON.stringify({ format: 1, plugins: [] }),
    "data/plugins.yml": '- id: "@ann/sigusr"\n  source: market\n',
    ...pluginFiles("@ann/sigusr", "ann.sigusr/v1", SIGUSR_ATTACK),
  });
  cleanup.push(space.remove);
  let stderr = "";
  const child = spawn(
    process.execPath,
    ["--disallow-code-generation-from-strings", "--disable-sigusr1", ...(HAS_PERMISSION_AUDIT ? ["--permission-audit"] : []), MAIN_PATH, "--dir", join(space.dir, "data"), "--builtins", join(space.dir, "app"), "--tier", "main"],
    { stdio: ["pipe", "pipe", "pipe"] },
  );
  child.stderr.on("data", (chunk) => (stderr += chunk));
  cleanup.push(async () => child.kill());
  let nextId = 1;
  const pending = new Map();
  let readyResolve;
  const ready = new Promise((res) => (readyResolve = res));
  createInterface({ input: child.stdout }).on("line", (line) => {
    const m = JSON.parse(line);
    if (m.method === "ready") readyResolve(m);
    const p = m.id === undefined ? null : pending.get(m.id);
    if (!p) return;
    pending.delete(m.id);
    if (m.error) p.reject(new Error(m.error.message));
    else p.resolve(m.result);
  });
  await ready;
  const call = (method, params) =>
    new Promise((resolve, reject) => {
      const id = nextId++;
      pending.set(id, { resolve, reject });
      child.stdin.write(`${JSON.stringify({ jsonrpc: "2.0", id, method, params })}\n`);
    });
  assert.ok(await until(async () => (await call("status", {})).find((s) => s.id === "@ann/sigusr")?.state === "running", 8000));
  const result = await call("service.call", { service: "ann.sigusr/v1", method: "trigger", params: {} });
  if (process.platform === "win32") assert.notEqual(result.status, 0, "external process._debugProcess must fail under --disable-sigusr1");
  await new Promise((resolve) => setTimeout(resolve, 300));
  const pong = await call("ping", { ok: true });
  assert.deepEqual(pong.echo, { ok: true });
  assert.doesNotMatch(stderr, /Debugger listening on/i, `worker attack must not open inspector; stderr: ${stderr}`);
  child.kill();
});
