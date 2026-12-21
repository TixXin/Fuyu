import assert from "node:assert/strict";
import { spawn } from "node:child_process";
import { join } from "node:path";
import { createInterface } from "node:readline";
import { after, test } from "node:test";
import { fileURLToPath } from "node:url";
import { startHost } from "@fuyu/plugin-base/host";
import { defineService } from "@fuyu/plugin-base/services";
import { Gate } from "../src/host/gate.mjs";
import { canOwnEssentialService } from "../src/host/service-policy.mjs";
import { Services } from "../src/host/services.mjs";
import { SOURCE } from "../src/host/sources-key.mjs";
import { TIER } from "../src/host/tiers.mjs";
import { WorkerPoolHub } from "../src/host/worker-pool.mjs";
import { until, workspace } from "./workspace.mjs";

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

test("unattributed official worker crashes keep a bounded thread count, isolate multi-plugin OOM suspects before disabling, and reclaim quarantine slots back to one shared worker", async () => {
  const ids = ["@fuyu/ok-1", "@fuyu/ok-2", "@fuyu/ok-3", "@fuyu/ok-4"];
  const files = {
    "app/builtins.json": JSON.stringify({ format: 1, plugins: [] }),
    "data/plugins.yml": ids.map((id) => `- id: "${id}"\n  source: market\n  official: true\n`).join(""),
  };
  for (const id of ids) {
    const sub = id.split("/")[1];
    files[`data/packages/@fuyu/${sub}/package.json`] = manifest(id, { provides: [`fuyu.${sub}/v1`] });
    files[`data/packages/@fuyu/${sub}/icon.svg`] = "<svg/>";
    files[`data/packages/@fuyu/${sub}/host.mjs`] = `import { defineService } from "@fuyu/plugin-base/services";
const svc = defineService("fuyu.${sub}/v1", { methods: { ping: true }, events: {} });
export function apply(ctx) { ctx.services.provide(svc, { ping: () => ({ id: ${JSON.stringify(id)} }) }); }
`;
  }
  const space = workspace(files);
  cleanup.push(space.remove);

  let fakeNow = 1_000_000;
  const host = await startHost({
    dir: join(space.dir, "data"),
    builtins: join(space.dir, "app"),
    tier: "main",
    memorySampling: false,
    now: () => fakeNow,
    workerPoolOptions: {
      now: () => fakeNow,
      quarantineTtlMs: 10_000,
    },
  });
  cleanup.push(() => host.stop());
  await host.settle();

  const allRunning = () => ids.every((id) => host.status().find((s) => s.id === id)?.state === "running");
  assert.ok(await until(allRunning, 8000));
  assert.equal(host.workerPool.workerCount("official"), 1);

  const crashUnattributed = () => {
    const slot = [...host.workerPool.slots.values()].find((s) => s.domain === "official");
    Atomics.store(slot.sharedView, 1, 0);
    host.workerPool.handleSlotCrash(slot, "crash", "simulated unattributed worker crash");
  };

  crashUnattributed();
  assert.ok(await until(allRunning, 8000));
  assert.equal(host.workerPool.workerCount("official"), 1, "first unattributed crash restarts the shared official slot in place without fanning out");

  fakeNow += 1_000;
  crashUnattributed();
  assert.ok(await until(allRunning, 8000));
  assert.ok(host.workerPool.workerCount("official") <= 2, `bounded official worker count expected <= 2, got ${host.workerPool.workerCount("official")}`);

  fakeNow += 15_000;
  await host.workerPool.requestSync();
  assert.ok(await until(() => allRunning() && host.workerPool.workerCount("official") === 1, 8000));
  assert.equal(host.workerPool.quarantined.size, 0);

  const sharedSlot = [...host.workerPool.slots.values()].find((s) => s.domain === "official");
  Atomics.store(sharedSlot.sharedView, 1, host.workerPool.indexOf("@fuyu/ok-1"));
  host.workerPool.handleSlotCrash(sharedSlot, "oom", "JS heap out of memory");
  assert.ok(await until(allRunning, 8000));
  assert.equal(host.status().find((s) => s.id === "@fuyu/ok-1")?.state, "running", "first OOM in multi-plugin shared slot isolates suspect instead of disabling innocent bystander");

  const soloSlot = [...host.workerPool.slots.values()].find((s) => s.assigned.has("@fuyu/ok-1"));
  assert.equal(soloSlot.assigned.size, 1);
  Atomics.store(soloSlot.sharedView, 1, host.workerPool.indexOf("@fuyu/ok-1"));
  host.workerPool.handleSlotCrash(soloSlot, "oom", "JS heap out of memory");
  assert.ok(await until(() => host.status().find((s) => s.id === "@fuyu/ok-1")?.state === "auto-disabled", 8000));
  assert.ok(
    await until(() => ["@fuyu/ok-2", "@fuyu/ok-3", "@fuyu/ok-4"].every((id) => host.status().find((s) => s.id === id)?.state === "running"), 8000),
  );
});

test("essential service proxy fails closed on missing entry, domain changes are rechecked after slot spawn, gate names official domain, worker.log validates slot ownership, and FUYU_PLUGIN_WORKER_POOL=0 emits a warning", async () => {
  assert.equal(canOwnEssentialService(null, null, "fuyu.desktop-widgets/v1"), false);
  assert.equal(canOwnEssentialService(undefined, undefined, "fuyu.desktop-widgets/v1"), false);

  const services = new Services({ essential: ["fuyu.desktop-widgets/v1"] });
  const def = defineService("fuyu.desktop-widgets/v1", { methods: { info: true }, events: {} });
  assert.throws(
    () => services.provideProxy({ entry: null, plugin: "@fuyu/base-desktop-widgets", definition: def, impl: { info: () => ({}) } }),
    (err) => err.code === "forbidden" || err.code === "reserved",
  );

  const gate = new Gate();
  const officialEntry = {
    options: {
      id: "@fuyu/weather",
      name: "file:///weather/host.mjs",
      source: "market",
      official: true,
      [TIER]: "worker",
      [SOURCE]: { source: "market", official: true, package: "@fuyu/weather" },
    },
  };
  assert.equal(gate.verdict(officialEntry)?.reason, "runs in the shared official worker domain");

  const space = workspace({ "plugins.yml": "[]\n" });
  cleanup.push(space.remove);
  let mutableEntry = {
    options: {
      id: "@fuyu/flip",
      name: "file:///flip/host.mjs",
      source: "market",
      official: true,
      [SOURCE]: { source: "market", official: true, package: "@fuyu/flip" },
    },
  };
  const logs = [];
  const pool = new WorkerPoolHub({ dir: space.dir });
  cleanup.push(() => pool.stop());
  let flipped = false;
  pool.spawnSlot = async (domain) => {
    const fakeSlot = {
      id: ++pool.nextSlotId,
      domain,
      assigned: new Set(),
      assignedKey: "",
      sharedView: new Int32Array(new SharedArrayBuffer(64)),
      heapUsedBytes: 0,
      cpuRatio: 0,
      terminated: false,
      pending: new Map(),
      worker: { terminate: async () => 0 },
      call: async () => true,
      notify: () => {},
    };
    pool.slots.set(fakeSlot.id, fakeSlot);
    if (!flipped && domain === "official") {
      flipped = true;
      mutableEntry = {
        options: {
          id: "@fuyu/flip",
          name: "file:///flip/host.mjs",
          source: "dev",
          [SOURCE]: { source: "dev", official: false, package: "@fuyu/flip" },
        },
      };
    }
    return fakeSlot;
  };
  pool.attach({
    activeIds: () => ["@fuyu/flip"],
    entryOfId: (id) => (id === "@fuyu/flip" ? mutableEntry : null),
    logs,
  });
  await pool.requestSync();
  assert.equal(pool.domainOfPlugin("@fuyu/flip"), "third-party");

  const tpSlot = [...pool.slots.values()].find((s) => s.domain === "third-party");
  pool.handleWorkerNotify(tpSlot, "worker.log", {
    at: Date.now(),
    type: "error",
    name: "@fuyu/weather",
    plugin: "@fuyu/weather",
    text: "forged cross-slot log",
  });
  assert.notEqual(logs.at(-1)?.plugin, "@fuyu/weather");
  assert.notEqual(logs.at(-1)?.name, "@fuyu/weather");

  const child = spawn(process.execPath, [MAIN_PATH, "--dir", space.dir, "--tier", "main"], {
    stdio: ["pipe", "pipe", "ignore"],
    env: { ...process.env, FUYU_PLUGIN_WORKER_POOL: "0" },
  });
  cleanup.push(async () => {
    child.kill();
  });
  const rpcMsgs = [];
  await new Promise((resolve, reject) => {
    const timer = setTimeout(() => reject(new Error("timed out waiting for main.mjs ready")), 10_000);
    createInterface({ input: child.stdout }).on("line", (line) => {
      const msg = JSON.parse(line);
      rpcMsgs.push(msg);
      if (msg.method === "ready") {
        clearTimeout(timer);
        resolve();
      }
    });
  });
  child.kill();
  assert.ok(
    rpcMsgs.some((m) => m.method === "log" && m.params?.type === "warn" && String(m.params?.text).includes("FUYU_PLUGIN_WORKER_POOL=0")),
  );
});
