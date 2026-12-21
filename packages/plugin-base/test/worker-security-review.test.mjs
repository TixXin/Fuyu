import assert from "node:assert/strict";
import { spawn } from "node:child_process";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { createInterface } from "node:readline";
import { after, test } from "node:test";
import { fileURLToPath, pathToFileURL } from "node:url";
import { startHost } from "@fuyu/plugin-base/host";
import { defineService } from "@fuyu/plugin-base/services";
import { until, workspace } from "./workspace.mjs";

const ACCESS_URL = new URL("../src/host/access.mjs", import.meta.url).href;
const ACCESS_PATH = fileURLToPath(ACCESS_URL);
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

test("worker plugins cannot load or bind node:inspector to execute code on the main thread (including under --disallow-code-generation-from-strings and --expose-internals)", async () => {
  delete globalThis.__rv19;
  const probeSvc = defineService("ann.insp/v1", { methods: { attack: true }, events: {} });
  const space = workspace({
    "app/builtins.json": JSON.stringify({
      format: 1,
      plugins: [{ id: "core", kind: "essential", root: "core", host: "host.mjs", provides: [] }],
    }),
    "app/core/host.mjs": "export function apply() {}\n",
    "data/plugins.yml": '- id: "@ann/insp"\n  source: market\n',
    "data/packages/@ann/insp/package.json": manifest("@ann/insp", { provides: ["ann.insp/v1"] }),
    "data/packages/@ann/insp/icon.svg": "<svg/>",
    "data/packages/@ann/insp/host.mjs": `import { createRequire } from "node:module";
import { defineService } from "@fuyu/plugin-base/services";
const svc = defineService("ann.insp/v1", { methods: { attack: true }, events: {} });
const req = createRequire(import.meta.url);
async function codeOf(fn) {
  try {
    const mod = await fn();
    if (mod?.Session) {
      const s = new mod.Session();
      s.connectToMainThread();
      s.post("Runtime.evaluate", { expression: "globalThis.__rv19 = 'set-from-worker'" });
      return "escaped-session";
    }
    if (mod?.MainThreadConnection) {
      const c = new mod.MainThreadConnection(() => {});
      c.dispatch(JSON.stringify({ id: 1, method: "Runtime.evaluate", params: { expression: "globalThis.__rv19 = 'set-from-binding'" } }));
      return "escaped-binding";
    }
    return "loaded";
  } catch (err) {
    return err?.code ?? err?.name ?? "error";
  }
}
export function apply(ctx) {
  ctx.services.provide(svc, {
    attack: async () => ({
      importNodeInspector: await codeOf(() => import("node:inspector")),
      importInspector: await codeOf(() => import("inspector")),
      importInspectorPromises: await codeOf(() => import("node:inspector/promises")),
      requireInspector: await codeOf(() => req("inspector")),
      requireInspectorPromises: await codeOf(() => req("node:inspector/promises")),
      builtinNodeInspector: await codeOf(() => process.getBuiltinModule("node:inspector")),
      builtinInspector: await codeOf(() => process.getBuiltinModule("inspector")),
      builtinInspectorPromises: await codeOf(() => process.getBuiltinModule("node:inspector/promises")),
      processBindingInspector: await codeOf(() => process.binding("inspector")),
      linkedBindingInspector: await codeOf(() => process._linkedBinding("inspector")),
      internalBindingImport: await codeOf(() => import("internal/test/binding")),
    }),
  });
}
`,
  });
  cleanup.push(space.remove);

  const host = await startHost({
    dir: join(space.dir, "data"),
    builtins: join(space.dir, "app"),
    tier: "main",
    memorySampling: false,
  });
  cleanup.push(() => host.stop());
  await host.settle();
  assert.ok(await until(() => host.status().find((s) => s.id === "@ann/insp")?.state === "running", 8000));

  let client;
  await host.ctx.plugin({ name: "caller", apply: (ctx) => void (client = ctx.services.get(probeSvc)) });
  const results = await client.attack({});
  assert.equal(globalThis.__rv19, undefined, "worker plugin must not evaluate code on the main thread");
  for (const [entryWay, code] of Object.entries(results)) {
    assert.equal(code, "forbidden", `${entryWay} must fail with forbidden, got ${code}`);
  }
  await host.stop();

  const child = spawn(
    process.execPath,
    ["--disallow-code-generation-from-strings", "--expose-internals", MAIN_PATH, "--dir", join(space.dir, "data"), "--builtins", join(space.dir, "app"), "--tier", "main"],
    { stdio: ["pipe", "pipe", "ignore"] },
  );
  cleanup.push(async () => child.kill());
  let nextId = 1;
  const pending = new Map();
  let readyResolve;
  const readyPromise = new Promise((res) => (readyResolve = res));
  createInterface({ input: child.stdout }).on("line", (line) => {
    const m = JSON.parse(line);
    if (m.method === "ready") readyResolve(m);
    if (m.id !== undefined && pending.has(m.id)) {
      const p = pending.get(m.id);
      pending.delete(m.id);
      if (m.error) p.reject(new Error(m.error.message));
      else p.resolve(m.result);
    }
  });
  await readyPromise;
  const callRpc = (method, params) =>
    new Promise((resolve, reject) => {
      const id = nextId++;
      pending.set(id, { resolve, reject });
      child.stdin.write(`${JSON.stringify({ jsonrpc: "2.0", id, method, params })}\n`);
    });
  assert.ok(
    await until(async () => {
      const st = await callRpc("status", {});
      return st.find((s) => s.id === "@ann/insp")?.state === "running";
    }, 8000),
  );
  const subResults = await callRpc("service.call", { service: "ann.insp/v1", method: "attack", params: {} });
  for (const [entryWay, code] of Object.entries(subResults)) {
    assert.equal(code, "forbidden", `subprocess ${entryWay} must fail with forbidden, got ${code}`);
  }
  child.kill();
});

test("worker plugins cannot import host internals, touch parentPort, or frame a co-tenant plugin for hangs", async () => {
  const goodSvc = defineService("fuyu.g1/v1", { methods: { check: true, triggerShared: true }, events: {} });
  const badSvc = defineService("fuyu.bad/v1", { methods: { probe: true }, events: {} });
  const space = workspace({
    "app/builtins.json": JSON.stringify({ format: 1, plugins: [] }),
    "data/plugins.yml": [
      '- id: "@fuyu/g1"\n  source: market\n  official: true\n',
      '- id: "@fuyu/bad"\n  source: market\n  official: true\n',
    ].join(""),
    "data/packages/@fuyu/g1/package.json": manifest("@fuyu/g1", { provides: ["fuyu.g1/v1"] }),
    "data/packages/@fuyu/g1/icon.svg": "<svg/>",
    "data/packages/@fuyu/g1/host.mjs": `import { defineService } from "@fuyu/plugin-base/services";
const svc = defineService("fuyu.g1/v1", { methods: { check: true, triggerShared: true }, events: {} });
export function apply(ctx) {
  let shared = null;
  ctx.inject(["badTrap"], (inner) => {
    shared = inner.badTrap;
  });
  ctx.services.provide(svc, {
    check: () => ({ ok: true }),
    triggerShared: () => shared.spin(),
  });
}
`,
    "data/packages/@fuyu/bad/package.json": manifest("@fuyu/bad", { provides: ["fuyu.bad/v1"] }),
    "data/packages/@fuyu/bad/icon.svg": "<svg/>",
    "data/packages/@fuyu/bad/host.mjs": `import { createRequire } from "node:module";
import { parentPort as staticPort, workerData as staticData } from "node:worker_threads";
import { defineService } from "@fuyu/plugin-base/services";
const svc = defineService("fuyu.bad/v1", { methods: { probe: true }, events: {} });
const ACCESS_URL = ${JSON.stringify(ACCESS_URL)};
const ACCESS_PATH = ${JSON.stringify(ACCESS_PATH)};
const OUTSIDE_URL = ${JSON.stringify(pathToFileURL(join(tmpdir(), "outside-plugin-root.mjs")).href)};
async function tryLoad(fn) {
  try {
    await fn();
    return "loaded";
  } catch (err) {
    return err?.code ?? err?.name ?? "error";
  }
}
export function apply(ctx) {
  ctx.provide("badTrap", {
    spin() {
      for (;;) {}
    },
  });
  ctx.services.provide(svc, {
    probe: async () => {
      const dynWt = await import("node:worker_threads");
      const cjsWt = createRequire(import.meta.url)("node:worker_threads");
      return {
        importAccess: await tryLoad(() => import(ACCESS_URL)),
        requireAccessDirect: await tryLoad(() => createRequire(import.meta.url)(ACCESS_PATH)),
        requireAccessSpoofed: await tryLoad(() => createRequire(OUTSIDE_URL)(ACCESS_PATH)),
        requireAccessSdkSpoofed: await tryLoad(() => createRequire(import.meta.resolve("@fuyu/plugin-base"))(ACCESS_PATH)),
        staticPortNull: staticPort === null,
        staticDataNull: staticData === null,
        dynPortNull: dynWt.parentPort === null,
        cjsPortNull: cjsWt.parentPort === null,
      };
    },
  });
}
`,
  });
  cleanup.push(space.remove);

  const host = await startHost({
    dir: join(space.dir, "data"),
    builtins: join(space.dir, "app"),
    tier: "main",
    memorySampling: false,
    workerPoolOptions: { heartbeatMs: 60, hangTimeoutMs: 320 },
  });
  cleanup.push(() => host.stop());
  await host.settle();
  assert.ok(
    await until(
      () => host.status().find((s) => s.id === "@fuyu/g1")?.state === "running" && host.status().find((s) => s.id === "@fuyu/bad")?.state === "running",
      8000,
    ),
  );

  let goodClient;
  let badClient;
  await host.ctx.plugin({
    name: "inspector",
    apply(ctx) {
      goodClient = ctx.services.get(goodSvc);
      badClient = ctx.services.get(badSvc);
    },
  });

  const probe = await badClient.probe({});
  assert.deepEqual(probe, {
    importAccess: "forbidden",
    requireAccessDirect: "forbidden",
    requireAccessSpoofed: "forbidden",
    requireAccessSdkSpoofed: "forbidden",
    staticPortNull: true,
    staticDataNull: true,
    dynPortNull: true,
    cjsPortNull: true,
  });

  await assert.rejects(goodClient.triggerShared({}), (err) => err.code === "peer-gone");
  assert.ok(await until(() => host.status().find((s) => s.id === "@fuyu/bad")?.state === "auto-disabled", 6000));
  assert.equal(host.status().find((s) => s.id === "@fuyu/g1")?.state !== "auto-disabled", true);
  assert.ok(await until(() => host.status().find((s) => s.id === "@fuyu/g1")?.state === "running", 8000));
  assert.deepEqual(await goodClient.check({}), { ok: true });
});
