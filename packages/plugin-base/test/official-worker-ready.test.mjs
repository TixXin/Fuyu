import assert from "node:assert/strict";
import { readFileSync, writeFileSync } from "node:fs";
import { join } from "node:path";
import { test } from "node:test";
import { defineService } from "@fuyu/plugin-base/services";
import { startHost } from "@fuyu/plugin-base/host";
import { ExpiringQuarantine } from "../src/host/worker-faults.mjs";
import { WorkerPoolHub } from "../src/host/worker-pool.mjs";
import { createWorkerSlot } from "../src/host/worker-slot.mjs";
import { cleanup, eventually, launch } from "./peer-harness.mjs";
import { config, sleep, workspace } from "./workspace.mjs";

const OFFICIAL = "@fuyu/slow";
const THIRD = "@ann/quick";
const CALM = "@fuyu/calm";

const manifest = (id, app = {}) =>
  JSON.stringify({
    name: id,
    version: "1.0.0",
    type: "module",
    license: "MIT",
    repository: `github:${id.startsWith("@fuyu/") ? "TixXin" : "ann"}/plugins`,
    engines: { fuyu: ">=0.3.18" },
    fuyu: { manifest: 1, displayName: { "zh-CN": id, en: id }, description: { "zh-CN": "测试", en: "Test" }, icon: "icon.svg", categories: ["utilities"], host: "host.mjs", ...app },
  });

function pack(plugins) {
  const files = {
    "plugins.yml": config(plugins.map(({ id }) => ({ id: `"${id}"`, name: "./host.mjs", extra: `  source: market\n${id.startsWith("@fuyu/") ? "  official: true\n" : ""}` }))),
  };
  for (const { id, host, app } of plugins) {
    files[`packages/${id}/package.json`] = manifest(id, app);
    files[`packages/${id}/icon.svg`] = "<svg/>";
    files[`packages/${id}/host.mjs`] = host;
  }
  const space = workspace(files);
  cleanup.push(space.remove);
  return space.dir;
}

const waitsForFile = `import { existsSync } from "node:fs";
export async function apply(ctx) {
  while (!existsSync(new URL("./go", import.meta.url))) await new Promise((resolve) => setTimeout(resolve, 20));
}
`;

test("the host is ready while the official worker domain is still starting, and reports it once it is up", async () => {
  const dir = pack([
    { id: OFFICIAL, host: waitsForFile, app: { client: { island: "host.mjs" } } },
    { id: THIRD, host: "export function apply() {}\n" },
  ]);
  const host = launch(dir, ["--tier", "main"]);
  const clientPaths = [];
  host.onNotify((method, params) => method === "clients" && clientPaths.push(params.paths));
  const ready = await host.next((message) => message.method === "ready" || message.method === "fatal", 20_000);
  assert.equal(ready.method, "ready", JSON.stringify(ready));
  const states = Object.fromEntries(ready.params.plugins.map((plugin) => [plugin.id, plugin.state]));
  assert.equal(states[THIRD], "running", "third-party workers are still waited for");
  assert.equal(states[OFFICIAL], "loading");

  writeFileSync(join(dir, "packages", ...OFFICIAL.split("/"), "go"), "");
  await eventually(async () => (await host.call("status")).find((plugin) => plugin.id === OFFICIAL)?.state === "running", "the official plugin to run after ready");
  await eventually(() => clientPaths.at(-1)?.some((path) => path.includes(OFFICIAL)), "Rust to hear about the official plugin's window code");
});

const probe = (id) => `import { defineService } from "@fuyu/plugin-base/services";
const svc = defineService("${id.slice(1).replace("/", ".")}/v1", { methods: { sync: true, later: true }, events: {} });
const spin = (ms) => {
  const end = performance.now() + ms;
  while (performance.now() < end);
};
export function apply(ctx) {
  ctx.services.provide(svc, {
    sync: ({ ms }) => (spin(ms), true),
    later: async ({ ms }) => {
      await new Promise((resolve) => setTimeout(resolve, 5));
      spin(ms);
      return true;
    },
  });
}
`;

test("workers of both domains name the plugin that runs, also after an await", async () => {
  const dir = pack([CALM, THIRD].map((id) => ({ id, host: probe(id), app: { provides: [`${id.slice(1).replace("/", ".")}/v1`] } })));
  const host = await startHost({ dir, tier: "main", memorySampling: false });
  cleanup.push(() => host.stop());
  await host.settle();
  const seenDuring = async (id, method) => {
    const service = defineService(`${id.slice(1).replace("/", ".")}/v1`, { methods: { sync: true, later: true }, events: {} });
    const slot = [...host.workerPool.slots.values()].find((item) => item.assigned.has(id));
    const seen = new Set();
    let done = false;
    const call = host.serviceHub.invoke(service.name, method, { ms: 300 }, { plugin: "host" }).finally(() => (done = true));
    while (!done) {
      seen.add(host.workerPool.indexToPlugin.get(Atomics.load(slot.sharedView, 1)) ?? null);
      await new Promise((resolve) => setTimeout(resolve, 5));
    }
    await call;
    return seen.has(id);
  };
  for (const id of [CALM, THIRD]) {
    assert.equal(await seenDuring(id, "sync"), true, `${id} while its handler runs`);
    assert.equal(await seenDuring(id, "later"), true, `${id} after an await`);
  }
});

const STARTS_ALLOWED = 6;
const CASE = { timeout: 30_000 };
const starts = (dir, id) => readFileSync(join(dir, "packages", ...id.split("/"), "starts"), "utf8").length;
const counted = `import { appendFileSync, readFileSync } from "node:fs";
const file = new URL("./starts", import.meta.url);
const started = () => (appendFileSync(file, "x"), readFileSync(file, "utf8").length);
`;
const calmHost = `${counted}export function apply() { started(); }\n`;
const FAULTS = {
  hang: "for (;;);",
  oom: "const kept = []; for (let i = 0; i < 10000; i += 1) kept.push(new Array(1000).fill(i));",
};
const faultyHost = (kind) => `${counted}export function apply() {
  if (started() > ${STARTS_ALLOWED}) return;
  void new Promise((resolve) => setTimeout(resolve, 200)).then(() => { ${FAULTS[kind]} });
}
`;

async function openOfficial(t, plugins, workerPoolOptions = {}) {
  const dir = pack(plugins);
  const openedAt = Date.now();
  const host = await startHost({ dir, tier: "main", memorySampling: false, workerPoolOptions: { now: () => openedAt, officialMaxOldGenerationSizeMb: 48, ...workerPoolOptions } });
  t.after(() => host.stop());
  await host.settle();
  const stateOf = (id) => host.status().find((plugin) => plugin.id === id)?.state;
  return { dir, host, stateOf };
}

const calmIds = (count) => Array.from({ length: count }, (_, index) => `@fuyu/calm-${index}`);
const FAULTY = "@fuyu/calm-faulty";

for (const [kind, count] of [["hang", 3], ["hang", 4], ["hang", 7], ["oom", 4]]) {
  test(`an official plugin that ends in ${kind} after an await is turned off without wearing down the other ${count - 1}`, CASE, async (t) => {
    const calm = calmIds(count - 1);
    const { dir, host, stateOf } = await openOfficial(t, [...calm.map((id) => ({ id, host: calmHost })), { id: FAULTY, host: faultyHost(kind) }], { now: Date.now, heartbeatMs: 50, hangTimeoutMs: 600 });
    await eventually(() => stateOf(FAULTY) === "auto-disabled" || starts(dir, FAULTY) > STARTS_ALLOWED, "the faulty official plugin to be turned off", CASE.timeout);
    assert.equal(stateOf(FAULTY), "auto-disabled", `still on after ${starts(dir, FAULTY)} starts`);
    assert.equal(host.status().find((plugin) => plugin.id === FAULTY).blocked.by, kind);
    await eventually(() => calm.every((id) => ["running", "auto-disabled"].includes(stateOf(id))), "the other official plugins to run", CASE.timeout);
    assert.deepEqual(calm.filter((id) => stateOf(id) !== "running"), [], "none of the others is turned off");
    const most = Math.max(...calm.map((id) => starts(dir, id)));
    assert.ok(most <= 3, `the others started ${most} times`);
  });
}

function answersAtOnce(pool, domain) {
  const slot = {
    id: ++pool.nextSlotId,
    domain,
    worker: { once: (_event, done) => done(), postMessage: () => {}, terminate: async () => 0 },
    sharedView: new Int32Array(new SharedArrayBuffer(64)),
    heapUsedBytes: 0,
    assigned: new Set(),
    assignedKey: "",
    round: 0,
    builds: new Map(),
    replacing: new Map(),
    pending: new Map(),
    terminated: false,
    notify() {},
    async call(method, params) {
      if (method === "worker.assign") pool.handleWorkerNotify(slot, "worker.state", { round: params.round, plugins: params.plugins.map(({ id }) => ({ id, state: "running" })) });
      return true;
    },
  };
  pool.slots.set(slot.id, slot);
  return slot;
}

function openWithoutThreads(t, ids, options) {
  patchSpawn(t, () => async function spawnSlot(domain) {
    return answersAtOnce(this, domain);
  });
  return openOfficial(t, ids.map((id) => ({ id, host: "export function apply() {}\n" })), options);
}

async function runAgain(host, active) {
  await host.workerPool.requestSync();
  assert.deepEqual(active().filter((id) => host.status().find((plugin) => plugin.id === id)?.state !== "running"), [], "every plugin still on runs again");
}

const slotOf = (host, id) => [...host.workerPool.slots.values()].find((slot) => slot.assigned.has(id));

async function crashUnnamed(host, slot, active) {
  Atomics.store(slot.sharedView, 1, 0);
  host.workerPool.handleSlotCrash(slot, "crash", "simulated crash that names nobody");
  await runAgain(host, active);
}

for (const count of [2, 3, 4, 7]) {
  test(`a crash that names nobody is narrowed down to the one plugin behind it among ${count}`, CASE, async (t) => {
    const calm = calmIds(count - 1);
    const { host, stateOf } = await openWithoutThreads(t, [...calm, FAULTY]);
    const active = () => [...calm, FAULTY].filter((id) => stateOf(id) !== "auto-disabled");
    let crashes = 0;
    while (stateOf(FAULTY) !== "auto-disabled" && crashes < 8) {
      crashes += 1;
      await crashUnnamed(host, slotOf(host, FAULTY), active);
      assert.ok(host.workerPool.workerCount("official") <= 2);
    }
    assert.equal(stateOf(FAULTY), "auto-disabled", `not found after ${crashes} crashes`);
    assert.deepEqual(active(), calm);
    assert.equal(host.workerPool.quarantined.size, 0);
  });
}

test("crashes that never settle on one plugin stop after a fixed number of restarts", CASE, async (t) => {
  const ids = calmIds(4);
  const { host, stateOf } = await openWithoutThreads(t, ids, { officialMaxOldGenerationSizeMb: 64 });
  const active = () => ids.filter((id) => stateOf(id) !== "auto-disabled");
  let crashes = 0;
  while (active().length === ids.length && crashes < 15) {
    crashes += 1;
    const fullest = [...host.workerPool.slots.values()].sort((a, b) => b.assigned.size - a.assigned.size)[0];
    await crashUnnamed(host, fullest, active);
  }
  assert.ok(active().length < ids.length, `nothing was turned off after ${crashes} crashes`);
  const off = host.status().find((plugin) => plugin.state === "auto-disabled");
  assert.equal(off.blocked.quotaMb, 64, "the message names the official quota");
});

async function runOutOfMemory(host, id, active) {
  const slot = slotOf(host, id);
  Atomics.store(slot.sharedView, 1, host.workerPool.indexOf(id));
  host.workerPool.handleSlotCrash(slot, "oom", "JS heap out of memory");
  await runAgain(host, active);
}

test("a plugin whose memory check was cut short by other crashes is checked alone again before it is turned off", CASE, async (t) => {
  const ids = [...calmIds(3), FAULTY];
  const { host, stateOf } = await openWithoutThreads(t, ids);
  const active = () => ids.filter((id) => stateOf(id) !== "auto-disabled");
  await runOutOfMemory(host, FAULTY, active);
  assert.equal(slotOf(host, FAULTY).assigned.size, 1);
  for (let crash = 0; crash < 2; crash += 1) await crashUnnamed(host, slotOf(host, "@fuyu/calm-0"), active);
  assert.ok(slotOf(host, FAULTY).assigned.size > 1, "the crashes put it next to others");
  await runOutOfMemory(host, FAULTY, active);
  assert.deepEqual(active(), ids, "nobody is turned off for a shared worker");
  assert.deepEqual([...slotOf(host, FAULTY).assigned], [FAULTY], "it has a worker of its own before the next check");
  assert.equal(host.workerPool.workerCount("official"), 2);
  await runOutOfMemory(host, FAULTY, active);
  assert.equal(stateOf(FAULTY), "auto-disabled");
});

test("turning off a third-party plugin that was checked alone keeps the crash count of the other workers", CASE, async (t) => {
  const ids = ["@ann/a", "@ann/b", "@ann/c", "@ann/d"];
  const { host, stateOf } = await openWithoutThreads(t, ids);
  const active = () => ids.filter((id) => stateOf(id) !== "auto-disabled");
  await runOutOfMemory(host, "@ann/d", active);
  await crashUnnamed(host, slotOf(host, "@ann/a"), active);
  await runOutOfMemory(host, "@ann/d", active);
  assert.deepEqual(active(), ["@ann/a", "@ann/b", "@ann/c"]);
  const { count, suspects } = host.workerPool.unattributedHistory.get("third-party") ?? {};
  assert.deepEqual({ count, suspects }, { count: 1, suspects: ["@ann/a", "@ann/b", "@ann/c"] });
});

test("crashes in one third-party worker leave another plugin's memory check alone and do not count on after a culprit is found", CASE, async (t) => {
  const ids = ["@ann/a", "@ann/b", "@ann/c", "@ann/d"];
  const { host, stateOf } = await openWithoutThreads(t, ids);
  const active = () => ids.filter((id) => stateOf(id) !== "auto-disabled");
  await runOutOfMemory(host, "@ann/d", active);
  await crashUnnamed(host, slotOf(host, "@ann/a"), active);
  assert.equal(host.workerPool.quarantined.has("@ann/d"), true);
  assert.equal(slotOf(host, "@ann/d").assigned.size, 1);
  assert.equal(host.workerPool.unattributedHistory.get("third-party").count, 1);
  await crashUnnamed(host, slotOf(host, "@ann/a"), active);
  assert.equal(stateOf("@ann/a"), "auto-disabled");
  assert.equal(host.workerPool.unattributedHistory.has("third-party"), false);
});

test("an official plugin that starts while the others are split joins one of the two workers", CASE, async (t) => {
  const ids = calmIds(4);
  const late = "@fuyu/late";
  let at = Date.now();
  const { host, stateOf } = await openWithoutThreads(t, [...ids, late], { now: () => at, quarantineTtlMs: 15_000 });
  const pool = host.workerPool;
  const every = pool.activeIds;
  pool.activeIds = () => every().filter((id) => id !== late);
  await pool.requestSync();
  for (let crash = 0; crash < 2; crash += 1) await crashUnnamed(host, slotOf(host, ids[0]), () => ids);
  assert.equal(pool.workerCount("official"), 2);
  const suspects = slotOf(host, ids[0]);
  at += 10_000;
  pool.activeIds = every;
  await pool.requestSync();
  assert.equal(stateOf(late), "running");
  assert.equal(pool.workerCount("official"), 2);
  assert.notEqual(slotOf(host, late), suspects, "it stays away from the suspects under test");
  at += 5_000;
  assert.equal(pool.quarantined.size, 0, "the late plugin does not make the split last longer");
});

test("a quarantine reports every expiry when its plugins were added at different times", (t) => {
  t.mock.timers.enable({ apis: ["setTimeout", "Date"], now: 1_000_000 });
  const left = [];
  const quarantine = new ExpiringQuarantine({ ttlMs: 1_000, onExpire: () => left.push([...quarantine]) });
  quarantine.add("@fuyu/first");
  t.mock.timers.tick(600);
  quarantine.add("@fuyu/second");
  t.mock.timers.tick(400);
  assert.deepEqual(left, [["@fuyu/second"]]);
  t.mock.timers.tick(600);
  assert.deepEqual(left, [["@fuyu/second"], []]);
});

function patchSpawn(t, wrap) {
  const original = WorkerPoolHub.prototype.spawnSlot;
  WorkerPoolHub.prototype.spawnSlot = wrap(original);
  t.after(() => (WorkerPoolHub.prototype.spawnSlot = original));
}

async function startEarly(t, dir, options = {}) {
  const host = await startHost({ ...options, dir, tier: "main", memorySampling: false, waitForOfficialWorkers: false });
  t.after(() => host.stop());
  await host.settle();
  return host;
}

test("an official worker that fails to start is logged and tried again while the host stays up", CASE, async (t) => {
  const stray = [];
  const onStray = (error) => stray.push(error);
  process.on("unhandledRejection", onStray);
  t.after(() => process.off("unhandledRejection", onStray));
  let broken = true;
  patchSpawn(t, (original) => function spawnSlot(domain) {
    if (domain === "official" && broken) return Promise.reject(new Error("the worker did not start"));
    return original.call(this, domain);
  });
  const reported = [];
  const host = await startEarly(t, pack([{ id: CALM, host: "export function apply() {}\n" }, { id: THIRD, host: "export function apply() {}\n" }]), { onLog: (entry) => reported.push(entry) });
  const stateOf = (id) => host.status().find((plugin) => plugin.id === id)?.state;
  assert.equal(stateOf(THIRD), "running");
  assert.equal(stateOf(CALM), "loading");
  await sleep(50);
  broken = false;
  await eventually(() => stateOf(CALM) === "running", "the official plugin to run after the retries", 15_000);
  assert.deepEqual(stray, []);
  const failures = reported.filter((entry) => entry.type === "error" && entry.text.includes("the worker did not start"));
  assert.ok(failures.length > 0, "the failure is reported to Rust, not only kept in memory");
  assert.ok(failures.every((entry) => host.logs.includes(entry)));
});

test("a worker thread that ends before it is ready fails its start instead of leaving it pending", CASE, async () => {
  const crashed = [];
  const start = createWorkerSlot({ id: 1, workerData: {}, resourceLimits: {}, timeoutMs: 1_000, onNotify() {}, onCall() {}, onCrash: () => crashed.push(1), onSpawn: (worker) => void worker.terminate() });
  await assert.rejects(Promise.race([start, sleep(5_000).then(() => "pending")]).then((value) => assert.notEqual(value, "pending", "the start is still pending")).then(() => assert.fail("started")), /exited before it was ready/);
  assert.deepEqual(crashed, []);
});

test("stopping the host waits for an official worker that is still starting", CASE, async (t) => {
  let settled = false;
  patchSpawn(t, (original) => function spawnSlot(domain) {
    return original.call(this, domain).finally(() => (settled = true));
  });
  const host = await startEarly(t, pack([{ id: CALM, host: "export function apply() {}\n" }]));
  assert.equal(settled, false);
  await host.stop();
  assert.equal(settled, true);
});

test("a language switch while the official worker is starting reaches its plugins", CASE, async (t) => {
  patchSpawn(t, (original) => function spawnSlot(domain) {
    const starting = original.call(this, domain);
    this.setLocale("en");
    return starting;
  });
  const id = "@fuyu/tongue";
  const host = await startEarly(
    t,
    pack([{
      id,
      host: `import { defineService } from "@fuyu/plugin-base/services";
export const inject = ["locale"];
export function apply(ctx) {
  ctx.services.provide(defineService("fuyu.tongue/v1", { methods: { now: true }, events: {} }), { now: () => ctx.locale.current });
}
`,
      app: { provides: ["fuyu.tongue/v1"] },
    }]),
  );
  await eventually(() => host.status().find((plugin) => plugin.id === id)?.state === "running", "the official plugin to run");
  await eventually(async () => (await host.serviceHub.invoke("fuyu.tongue/v1", "now", {}, { plugin: "host" })) === "en", "the official worker to follow the switch", 3_000);
});
