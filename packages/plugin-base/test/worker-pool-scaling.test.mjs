import assert from "node:assert/strict";
import { join } from "node:path";
import { after, test } from "node:test";
import { startHost } from "@fuyu/plugin-base/host";
import { defineService } from "@fuyu/plugin-base/services";
import { launch } from "./peer-harness.mjs";
import { until, workspace } from "./workspace.mjs";

const MB = 1024 * 1024;
const HEAP_QUOTA_MB = 256;
const SATURATED_RATIO = 0.25;
const HELD_MB = 96;

globalThis.__threadTag = 0;
const cleanup = [];
after(async () => {
  for (const fn of cleanup.splice(0).reverse()) await fn();
});

function manifest(name, app = {}) {
  const owner = name.split("/")[0].slice(1);
  return JSON.stringify({
    name,
    version: "1.0.0",
    type: "module",
    license: "MIT",
    repository: `github:${owner}/plugins`,
    engines: { fuyu: ">=0.5.0" },
    fuyu: {
      manifest: 1,
      displayName: { "zh-CN": `插件${name}`, en: `Plugin ${name}` },
      description: { "zh-CN": "测试", en: "Test" },
      icon: "icon.svg",
      categories: ["utilities"],
      ...app,
    },
  });
}

test("worker pool packs plugins into an existing healthy worker up to capacity or load saturation, scales out on demand, and recycles idle extra workers", async () => {
  const p4V1 = defineService("ann.p4/v1", { methods: { info: true, holdHeap: true }, events: {} });
  const p5V1 = defineService("ann.p5/v1", { methods: { info: true }, events: {} });
  const coreMsgV1 = defineService("messages/v1", { methods: { notify: true }, events: {} });

  const space = workspace({
    "app/builtins.json": JSON.stringify({
      format: 1,
      plugins: [{ id: "messages", kind: "builtin", root: "messages", host: "index.mjs" }],
    }),
    "app/messages/index.mjs": [
      'import { defineService } from "@fuyu/plugin-base/services";',
      'const coreMsgV1 = defineService("messages/v1", { methods: { notify: true }, events: {} });',
      "export function apply(ctx) {",
      "  ctx.services.provide(coreMsgV1, { notify: async () => ({ shown: true }) });",
      "}",
    ].join("\n"),
    "data/plugins.yml": [
      '- id: "@ann/p1"\n  source: market\n',
      '- id: "@ann/p2"\n  source: market\n',
      '- id: "@ann/p3"\n  source: market\n',
      '- id: "@ann/p4"\n  source: market\n',
      '- id: "@ann/p5"\n  source: market\n',
    ].join(""),
    "data/packages/@ann/p1/package.json": manifest("@ann/p1", { host: "host.mjs" }),
    "data/packages/@ann/p1/icon.svg": "<svg/>",
    "data/packages/@ann/p1/host.mjs": [
      'export const inject = ["messages/v1"];',
      "export function apply() {}",
    ].join("\n"),
    "data/packages/@ann/p2/package.json": manifest("@ann/p2", { host: "host.mjs" }),
    "data/packages/@ann/p2/icon.svg": "<svg/>",
    "data/packages/@ann/p2/host.mjs": "export function apply() {}\n",
    "data/packages/@ann/p3/package.json": manifest("@ann/p3", { host: "host.mjs" }),
    "data/packages/@ann/p3/icon.svg": "<svg/>",
    "data/packages/@ann/p3/host.mjs": "export function apply() {}\n",
    "data/packages/@ann/p4/package.json": manifest("@ann/p4", {
      host: "host.mjs",
      provides: ["ann.p4/v1"],
      activation: ["service:ann.p4/v1"],
      idleUnload: "5m",
    }),
    "data/packages/@ann/p4/icon.svg": "<svg/>",
    "data/packages/@ann/p4/host.mjs": [
      'const threadId = (globalThis.__threadTag ??= 1 + Math.random());',
      'import { defineService } from "@fuyu/plugin-base/services";',
      'const p4V1 = defineService("ann.p4/v1", { methods: { info: true, holdHeap: true }, events: {} });',
      "const held = [];",
      "export function apply(ctx) {",
      "  ctx.services.provide(p4V1, {",
      "    info: () => ({ threadId }),",
      "    holdHeap: ({ bytes }) => {",
      "      while (process.memoryUsage().heapUsed < bytes) held.push(new Array(131072).fill(held.length + 0.5));",
      "      return true;",
      "    },",
      "  });",
      "}",
    ].join("\n"),
    "data/packages/@ann/p5/package.json": manifest("@ann/p5", {
      host: "host.mjs",
      provides: ["ann.p5/v1"],
      activation: ["service:ann.p5/v1"],
      idleUnload: "5m",
    }),
    "data/packages/@ann/p5/icon.svg": "<svg/>",
    "data/packages/@ann/p5/host.mjs": [
      'const threadId = (globalThis.__threadTag ??= 1 + Math.random());',
      'import { defineService } from "@fuyu/plugin-base/services";',
      'const p5V1 = defineService("ann.p5/v1", { methods: { info: true }, events: {} });',
      "export function apply(ctx) {",
      "  ctx.services.provide(p5V1, { info: () => ({ threadId }) });",
      "}",
    ].join("\n"),
  });
  cleanup.push(space.remove);

  let nowMs = 2_000_000;
  const host = await startHost({
    dir: join(space.dir, "data"),
    builtins: join(space.dir, "app"),
    tier: "main",
    memorySampling: false,
    idleCheckMs: 60_000,
    now: () => nowMs,
    workerPoolOptions: {
      maxWorkers: 4,
      maxPluginsPerWorker: 3,
      maxOldGenerationSizeMb: HEAP_QUOTA_MB,
      maxSlotHeapRatio: SATURATED_RATIO,
    },
  });
  cleanup.push(() => host.stop());
  await host.settle();

  assert.ok(
    await until(() => ["@ann/p1", "@ann/p2", "@ann/p3"].every((id) => host.status().find((p) => p.id === id)?.state === "running"), 8000),
    "startup plugins including one injecting messages/v1 reach running",
  );
  assert.equal(host.workerPool.workerCount(), 1, "3 plugins pack into 1 worker instead of scattering across 3 workers");
  void coreMsgV1;

  let c4;
  let c5;
  await host.ctx.plugin({
    name: "caller",
    apply(ctx) {
      c4 = ctx.services.get(p4V1);
      c5 = ctx.services.get(p5V1);
    },
  });

  const r4 = await c4.info({});
  assert.ok(r4.threadId > 0);
  assert.equal(host.workerPool.workerCount(), 2, "4th plugin spills into a 2nd worker once slot #1 reaches maxPluginsPerWorker=3");

  const slot2 = [...host.workerPool.slots.values()].find((s) => s.assigned.has("@ann/p4"));
  assert.ok(slot2);
  await c4.holdHeap({ bytes: HELD_MB * MB });
  assert.ok(await until(() => slot2.heapUsedBytes >= HEAP_QUOTA_MB * MB * SATURATED_RATIO), "slot #2 reports the heap @ann/p4 holds");

  const r5 = await c5.info({});
  assert.notEqual(r5.threadId, r4.threadId, "high heap load on slot #2 spills @ann/p5 onto a 3rd worker");
  assert.equal(host.workerPool.workerCount(), 3);

  nowMs += 360_000;
  host.unloading.check();
  await host.settle();
  assert.ok(await until(() => host.workerPool.workerCount() === 1, 5000), "both extra workers are terminated promptly when @ann/p4 and @ann/p5 idle-unload");
});

test("FUYU_PLUGIN_WORKER_POOL=0 and enableWorkerPool=false bypass the worker pool while keeping restricted plugins isolated", async () => {
  const inMainV1 = defineService("ann.inmain/v1", { methods: { where: true }, events: {} });
  const space = workspace({
    "plugins.yml": [
      '- id: "@ann/inmain"\n  source: market\n',
      '- id: "@ann/untrusted"\n  source: manual\n',
    ].join(""),
    "packages/@ann/inmain/package.json": manifest("@ann/inmain", {
      host: "host.mjs",
      provides: ["ann.inmain/v1"],
      network: ["api.allowed.example"],
    }),
    "packages/@ann/inmain/icon.svg": "<svg/>",
    "packages/@ann/inmain/host.mjs": [
      'import { isMainThread } from "node:worker_threads";',
      'import { defineService } from "@fuyu/plugin-base/services";',
      'const inMainV1 = defineService("ann.inmain/v1", { methods: { where: true }, events: {} });',
      "export function apply(ctx) {",
      "  ctx.services.provide(inMainV1, { where: () => ({ isMainThread, pid: process.pid }) });",
      "}",
    ].join("\n"),
    "packages/@ann/untrusted/package.json": manifest("@ann/untrusted", { host: "host.mjs" }),
    "packages/@ann/untrusted/icon.svg": "<svg/>",
    "packages/@ann/untrusted/host.mjs": "export function apply() {}\n",
  });
  cleanup.push(space.remove);

  const directHost = await startHost({
    dir: space.dir,
    tier: "main",
    enableWorkerPool: false,
    memorySampling: false,
  });
  cleanup.push(() => directHost.stop());
  await directHost.settle();

  assert.equal(directHost.workerPool, null);
  assert.equal(directHost.status().find((p) => p.id === "@ann/inmain")?.state, "running");
  assert.equal(directHost.status().find((p) => p.id === "@ann/untrusted")?.tier, "restricted");

  let client;
  await directHost.ctx.plugin({
    name: "inspector",
    apply(ctx) {
      client = ctx.services.get(inMainV1);
    },
  });
  assert.deepEqual(await client.where({}), { isMainThread: true, pid: process.pid });
  await directHost.stop();

  const prevEnv = process.env.FUYU_PLUGIN_WORKER_POOL;
  process.env.FUYU_PLUGIN_WORKER_POOL = "0";
  let child;
  try {
    child = launch(space.dir, ["--tier", "main"]);
  } finally {
    if (prevEnv === undefined) delete process.env.FUYU_PLUGIN_WORKER_POOL;
    else process.env.FUYU_PLUGIN_WORKER_POOL = prevEnv;
  }
  const ready = await child.next((m) => m.method === "ready");
  const inMainStatus = ready.params.plugins.find((p) => p.id === "@ann/inmain");
  const untrustedStatus = ready.params.plugins.find((p) => p.id === "@ann/untrusted");
  assert.equal(inMainStatus?.state, "running");
  assert.equal(inMainStatus?.tier, undefined);
  assert.equal(untrustedStatus?.tier, "restricted");
  assert.deepEqual(ready.params.restricted, ["@ann/untrusted"]);
});
