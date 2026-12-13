import assert from "node:assert/strict";
import { join } from "node:path";
import { after, test } from "node:test";
import { startHost } from "@fuyu/plugin-base/host";
import { defineService } from "@fuyu/plugin-base/services";
import { WorkerPoolHub } from "../src/host/worker-pool.mjs";
import { until, workspace } from "./workspace.mjs";

const cleanup = [];
after(async () => {
  for (const fn of cleanup.splice(0).reverse()) await fn();
});

function manifest(name, app = {}) {
  const owner = name.split("/")[0].slice(1);
  return JSON.stringify({
    name, version: "1.0.0", type: "module", license: "MIT", repository: `github:${owner}/plugins`, engines: { fuyu: ">=0.5.0" },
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

test("tier=main spawns 0 workers for built-ins, client-only, and dormant plugins, wakes lazily, and recycles idle workers with lifecycle snapshots", async () => {
  const lazyV1 = defineService("ann.lazy/v1", { methods: { bump: true }, events: {} });
  const space = workspace({
    "app/builtins.json": JSON.stringify({
      format: 1,
      plugins: [{ id: "core-clock", kind: "essential", root: "core-clock", host: "index.mjs" }],
    }),
    "app/core-clock/index.mjs": [
      'import { defineService } from "@fuyu/plugin-base/services";',
      'const coreV1 = defineService("core-clock/v1", { methods: { ping: true }, events: {} });',
      "export function apply(ctx) {",
      '  ctx.services.provide(coreV1, { ping: () => ({ ok: true, pid: process.pid }) });',
      "}",
    ].join("\n"),
    "data/plugins.yml": [
      '- id: "@ann/ui-only"\n  source: market\n',
      '- id: "@ann/lazy"\n  source: market\n',
    ].join(""),
    "data/packages/@ann/ui-only/package.json": manifest("@ann/ui-only", { client: { settings: "ui.mjs" } }),
    "data/packages/@ann/ui-only/icon.svg": "<svg/>",
    "data/packages/@ann/ui-only/ui.mjs": "export default () => null;\n",
    "data/packages/@ann/lazy/package.json": manifest("@ann/lazy", {
      host: "host.mjs",
      provides: ["ann.lazy/v1"],
      activation: ["service:ann.lazy/v1"],
      idleUnload: "5m",
    }),
    "data/packages/@ann/lazy/icon.svg": "<svg/>",
    "data/packages/@ann/lazy/host.mjs": [
      'import { defineService } from "@fuyu/plugin-base/services";',
      'const lazyV1 = defineService("ann.lazy/v1", { methods: { bump: true }, events: {} });',
      "export function apply(ctx) {",
      "  let count = 0;",
      "  ctx.lifecycle.onResume((saved) => { if (typeof saved?.count === 'number') count = saved.count; });",
      "  ctx.lifecycle.onSuspend(() => ({ count }));",
      "  ctx.services.provide(lazyV1, { bump: () => ({ count: ++count }) });",
      "}",
    ].join("\n"),
  });
  cleanup.push(space.remove);

  let nowMs = 1_000_000;
  const host = await startHost({
    dir: join(space.dir, "data"),
    builtins: join(space.dir, "app"),
    tier: "main",
    memorySampling: false,
    idleCheckMs: 60_000,
    now: () => nowMs,
  });
  cleanup.push(() => host.stop());
  await host.settle();

  assert.equal(host.workerPool.workerCount(), 0, "0 workers when third-party plugins are client-only or dormant");
  assert.equal(host.status().find((p) => p.id === "@ann/lazy")?.state, "dormant");

  let client;
  await host.ctx.plugin({
    name: "caller",
    apply(ctx) {
      client = ctx.services.get(lazyV1);
    },
  });

  assert.deepEqual(await client.bump({}), { count: 1 });
  assert.deepEqual(await client.bump({}), { count: 2 });
  assert.equal(host.workerPool.workerCount(), 1, "1 worker spawned on demand");

  nowMs += 360_000;
  host.unloading.check();
  await host.settle();
  assert.ok(await until(() => host.workerPool.workerCount() === 0, 5000), "idle worker terminated when active plugins drop to 0");
  assert.equal(host.status().find((p) => p.id === "@ann/lazy")?.state, "dormant");

  assert.deepEqual(await client.bump({}), { count: 3 }, "onResume restored snapshot in fresh worker");
  assert.equal(host.workerPool.workerCount(), 1);
});

test("single-plugin infinite loop in shared worker auto-disables only the culprit, prompts the user, keeps built-ins alive, and re-homes innocent bystander", async () => {
  const coreV1 = defineService("core-keep/v1", { methods: { alive: true }, events: {} });
  const goodV1 = defineService("bob.good/v1", { methods: { greet: true }, events: {} });
  const notices = [];
  const remindersPushed = [];
  const mockRpc = {
    handle() {},
    async call(method, params) {
      if (method === "reminders.push") {
        remindersPushed.push(params);
        return { route: "system", shown: true };
      }
      return {};
    },
  };

  const space = workspace({
    "app/builtins.json": JSON.stringify({
      format: 1,
      plugins: [
        { id: "core-keep", kind: "essential", root: "core-keep", host: "index.mjs" },
        { id: "replaceable-svc", kind: "builtin", root: "replaceable-svc", host: "index.mjs" },
      ],
    }),
    "app/core-keep/index.mjs": [
      'import { defineService } from "@fuyu/plugin-base/services";',
      'const coreV1 = defineService("core-keep/v1", { methods: { alive: true }, events: {} });',
      "export function apply(ctx) {",
      "  ctx.services.provide(coreV1, { alive: () => ({ ok: true, pid: process.pid }) });",
      "}",
    ].join("\n"),
    "app/replaceable-svc/index.mjs": [
      'import { defineService } from "@fuyu/plugin-base/services";',
      'const repV1 = defineService("replaceable/v1", { methods: { who: true }, events: {} });',
      "export function apply(ctx) {",
      '  ctx.services.provide(repV1, { who: () => ({ owner: "builtin" }) });',
      "}",
    ].join("\n"),
    "data/plugins.yml": [
      '- id: "@bob/good"\n  source: market\n',
      '- id: "@ann/hang"\n  source: market\n',
    ].join(""),
    "data/packages/@bob/good/package.json": manifest("@bob/good", {
      host: "host.mjs",
      provides: ["bob.good/v1"],
    }),
    "data/packages/@bob/good/icon.svg": "<svg/>",
    "data/packages/@bob/good/host.mjs": [
      'import { defineService } from "@fuyu/plugin-base/services";',
      'const goodV1 = defineService("bob.good/v1", { methods: { greet: true }, events: {} });',
      "export function apply(ctx) {",
      "  ctx.services.provide(goodV1, { greet: ({ name }) => ({ hello: name }) });",
      "}",
    ].join("\n"),
    "data/packages/@ann/hang/package.json": manifest("@ann/hang", {
      host: "host.mjs",
      replaces: ["replaceable/v1"],
      commands: [{ id: "spin", title: { "zh-CN": "卡死", en: "Spin" } }],
    }),
    "data/packages/@ann/hang/icon.svg": "<svg/>",
    "data/packages/@ann/hang/host.mjs": [
      'import { defineService } from "@fuyu/plugin-base/services";',
      'const repV1 = defineService("replaceable/v1", { methods: { who: true }, events: {} });',
      'export const inject = ["commands"];',
      "export function apply(ctx) {",
      '  ctx.services.provide(repV1, { who: () => ({ owner: "@ann/hang" }) });',
      '  ctx.commands.register("spin", async () => {',
      "    await Promise.resolve();",
      "    for (;;) {}",
      "  });",
      "}",
    ].join("\n"),
  });
  cleanup.push(space.remove);

  const repV1 = defineService("replaceable/v1", { methods: { who: true }, events: {} });
  const host = await startHost({
    dir: join(space.dir, "data"),
    builtins: join(space.dir, "app"),
    tier: "main",
    rpc: mockRpc,
    memorySampling: false,
    workerPoolOptions: {
      maxWorkers: 1,
      heartbeatMs: 60,
      hangTimeoutMs: 320,
      onFaultNotice: (n) => notices.push(n),
    },
  });
  cleanup.push(() => host.stop());
  await host.settle();

  let coreClient;
  let goodClient;
  let repClient;
  await host.ctx.plugin({
    name: "inspector",
    apply(ctx) {
      coreClient = ctx.services.get(coreV1);
      goodClient = ctx.services.get(goodV1);
      repClient = ctx.services.get(repV1);
    },
  });

  assert.ok(await until(() => host.status().find((p) => p.id === "@bob/good")?.state === "running" && host.status().find((p) => p.id === "@ann/hang")?.state === "running", 8000));
  assert.equal(host.workerPool.workerCount(), 1, "both plugins share 1 worker");
  const mainPidBefore = (await coreClient.alive({})).pid;
  assert.deepEqual(await goodClient.greet({ name: "Fuyu" }), { hello: "Fuyu" });
  assert.deepEqual(await repClient.who({}), { owner: "@ann/hang" });

  const spinCall = host.commands.run({ plugin: "@ann/hang", command: "spin", args: {} });
  const duringHang = await coreClient.alive({});
  assert.equal(duringHang.ok, true, "main host built-in stays responsive while worker spins");
  assert.equal(duringHang.pid, mainPidBefore);

  await assert.rejects(spinCall, (err) => err.code === "peer-gone");

  assert.ok(await until(() => host.status().find((p) => p.id === "@ann/hang")?.state === "auto-disabled", 5000));
  const hangStatus = host.status().find((p) => p.id === "@ann/hang");
  assert.equal(hangStatus.blocked?.by, "hang");
  const hangDiag = host.diagnose("@ann/hang");
  assert.equal(hangDiag.problems[0]?.code, "paused-hang");

  assert.ok(await until(() => remindersPushed.length === 1 && notices.length === 1, 3000));
  assert.equal(remindersPushed[0].pluginId, "@ann/hang");
  assert.match(remindersPushed[0].reminder.title, /无响应/);

  assert.deepEqual(await repClient.who({}), { owner: "builtin" }, "yielded built-in service restored automatically");
  assert.ok(await until(() => host.status().find((p) => p.id === "@bob/good")?.state === "running", 8000), "innocent bystander re-homed onto fresh worker");
  assert.deepEqual(await goodClient.greet({ name: "Survivor" }), { hello: "Survivor" });
  assert.equal((await coreClient.alive({})).pid, mainPidBefore, "main host never restarted");
});

test("single-plugin heap OOM kills only its worker, auto-disables culprit, prompts user, and leaves main host and built-ins intact", async () => {
  const coreV1 = defineService("core-oom/v1", { methods: { check: true }, events: {} });
  const remindersPushed = [];
  const mockRpc = {
    handle() {},
    async call(method, params) {
      if (method === "reminders.push") {
        remindersPushed.push(params);
        return { route: "system", shown: true };
      }
      return {};
    },
  };

  const space = workspace({
    "app/builtins.json": JSON.stringify({
      format: 1,
      plugins: [{ id: "core-oom", kind: "essential", root: "core-oom", host: "index.mjs" }],
    }),
    "app/core-oom/index.mjs": [
      'import { defineService } from "@fuyu/plugin-base/services";',
      'const coreV1 = defineService("core-oom/v1", { methods: { check: true }, events: {} });',
      "export function apply(ctx) {",
      "  ctx.services.provide(coreV1, { check: () => ({ ok: true, pid: process.pid }) });",
      "}",
    ].join("\n"),
    "data/plugins.yml": '- id: "@ann/hog"\n  source: market\n',
    "data/packages/@ann/hog/package.json": manifest("@ann/hog", {
      host: "host.mjs",
      commands: [{ id: "eat", title: { "zh-CN": "占内存", en: "Eat" } }],
    }),
    "data/packages/@ann/hog/icon.svg": "<svg/>",
    "data/packages/@ann/hog/host.mjs": [
      'export const inject = ["commands"];',
      "export function apply(ctx) {",
      "  const leak = [];",
      '  ctx.commands.register("eat", () => {',
      "    for (;;) leak.push(new Array(250_000).fill(1));",
      "  });",
      "}",
    ].join("\n"),
  });
  cleanup.push(space.remove);

  const host = await startHost({
    dir: join(space.dir, "data"),
    builtins: join(space.dir, "app"),
    tier: "main",
    rpc: mockRpc,
    memorySampling: false,
    workerPoolOptions: {
      maxWorkers: 2,
      maxOldGenerationSizeMb: 16,
      maxYoungGenerationSizeMb: 2,
      heartbeatMs: 100,
      hangTimeoutMs: 30_000,
    },
  });
  cleanup.push(() => host.stop());
  await host.settle();

  let coreClient;
  await host.ctx.plugin({
    name: "checker",
    apply(ctx) {
      coreClient = ctx.services.get(coreV1);
    },
  });

  assert.ok(await until(() => host.status().find((p) => p.id === "@ann/hog")?.state === "running", 8000));
  const pidBefore = (await coreClient.check({})).pid;

  await assert.rejects(host.commands.run({ plugin: "@ann/hog", command: "eat", args: {} }));
  assert.ok(await until(() => host.status().find((p) => p.id === "@ann/hog")?.state === "auto-disabled", 8000));
  const hogStatus = host.status().find((p) => p.id === "@ann/hog");
  assert.equal(hogStatus.blocked?.by, "oom");
  assert.equal(host.diagnose("@ann/hog").problems[0]?.code, "paused-oom");
  assert.ok(await until(() => remindersPushed.length === 1, 3000));
  assert.match(remindersPushed[0].reminder.title, /内存超限/);
  assert.equal((await coreClient.check({})).pid, pidBefore);
});

async function napHost() {
  const pushed = [];
  const plugin = (body) => [
    'export const inject = ["commands"];',
    "const sleep = (ms) => Atomics.wait(new Int32Array(new SharedArrayBuffer(4)), 0, 0, ms);",
    "export function apply(ctx) {",
    `  ctx.commands.register("run", async (args) => { await Promise.resolve(); ${body} });`,
    "}",
  ].join("\n");
  const command = { host: "host.mjs", commands: [{ id: "run", title: { "zh-CN": "运行", en: "Run" } }] };
  const space = workspace({
    "app/builtins.json": JSON.stringify({ format: 1, plugins: [] }),
    "data/plugins.yml": '- id: "@ann/nap"\n  source: market\n- id: "@bob/echo"\n  source: market\n',
    "data/packages/@ann/nap/package.json": manifest("@ann/nap", command),
    "data/packages/@ann/nap/icon.svg": "<svg/>",
    "data/packages/@ann/nap/host.mjs": plugin('sleep(args?.ms); return "rested";'),
    "data/packages/@bob/echo/package.json": manifest("@bob/echo", command),
    "data/packages/@bob/echo/icon.svg": "<svg/>",
    "data/packages/@bob/echo/host.mjs": plugin("return args?.say ?? null;"),
  });
  cleanup.push(space.remove);
  const host = await startHost({
    dir: join(space.dir, "data"),
    builtins: join(space.dir, "app"),
    tier: "main",
    rpc: { handle() {}, call: async (method, params) => (method === "reminders.push" ? (pushed.push(params), { route: "system", shown: true }) : {}) },
    memorySampling: false,
    workerPoolOptions: { heartbeatMs: 60, hangTimeoutMs: 500 },
  });
  cleanup.push(() => host.stop());
  await host.settle();
  const stateOf = (id) => host.status().find((p) => p.id === id)?.state;
  const bothRun = () => until(() => stateOf("@ann/nap") === "running" && stateOf("@bob/echo") === "running", 20_000);
  assert.ok(await bothRun());
  const run = (plugin, args) => host.commands.run({ plugin, command: "run", args });
  return { host, pushed, stateOf, bothRun, run };
}

test("a worker that gets no CPU for longer than the hang timeout is waited for, and no plugin is blamed", async () => {
  const { pushed, stateOf, run } = await napHost();
  assert.equal(await run("@ann/nap", { ms: 800 }), "rested");
  assert.equal(stateOf("@ann/nap"), "running");
  assert.equal(await run("@bob/echo", { say: "still here" }), "still here");
  assert.deepEqual(pushed, []);
});

test("a plugin that blocks its worker for good starts again on its own, and is turned off when it keeps doing it", async () => {
  const { host, pushed, stateOf, bothRun, run } = await napHost();
  for (let round = 1; round <= 2; round += 1) {
    await assert.rejects(run("@ann/nap", {}), (error) => error.code === "peer-gone");
    assert.ok(await bothRun(), `both plugins run again after block ${round}: ${stateOf("@ann/nap")}, ${stateOf("@bob/echo")}`);
    assert.deepEqual(pushed, [], `nobody is told after block ${round}`);
    assert.equal(await run("@bob/echo", { say: round }), round);
  }
  await assert.rejects(run("@ann/nap", {}), (error) => error.code === "peer-gone");
  assert.ok(await until(() => stateOf("@ann/nap") === "auto-disabled", 5000));
  assert.equal(host.diagnose("@ann/nap").problems[0]?.code, "paused-hang");
  assert.ok(await until(() => pushed.length === 1, 3000));
  assert.equal(await run("@bob/echo", { say: "fine" }), "fine");
});

test("a worker that was still starting when the pool stopped does not outlive it", async () => {
  const space = workspace({ "plugins.yml": "[]\n" });
  cleanup.push(space.remove);
  const pool = new WorkerPoolHub({ dir: space.dir });
  const starting = pool.spawnSlot();
  await pool.stop();
  assert.equal(await starting, null);
  assert.equal(pool.workerCount(), 0);
});
