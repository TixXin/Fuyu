import assert from "node:assert/strict";
import { spawn } from "node:child_process";
import { once } from "node:events";
import { createInterface } from "node:readline";
import { fileURLToPath } from "node:url";
import { after, mock, test } from "node:test";
import { startHost } from "@fuyu/plugin-base/host";
import { config, until, workspace } from "./workspace.mjs";

const cleanup = [];
after(async () => {
  for (const step of cleanup.reverse()) await step();
});

function lazyPlugin(name, app, host) {
  return {
    [`${name}/package.json`]: JSON.stringify({
      name: `@ann/${name}`,
      version: "1.0.0",
      type: "module",
      license: "MIT",
      repository: "github:ann/plugins",
      engines: { fuyu: ">=0.5.0" },
      fuyu: { manifest: 1, displayName: { "zh-CN": name, en: name }, description: { "zh-CN": "按需", en: "On demand" }, icon: "icon.png", categories: ["utilities"], host: "host.mjs", ...app },
    }),
    [`${name}/host.mjs`]: host,
  };
}

const PROVIDER = lazyPlugin("lazy", { provides: ["ann.lazy/v1"], activation: ["service:ann.lazy/v1"] }, `import { defineService } from "@fuyu/plugin-base/services";
const lazyV1 = defineService("ann.lazy/v1", { methods: { ping: true }, events: {} });
export function apply(ctx) {
  globalThis.lazyApplied = (globalThis.lazyApplied ?? 0) + 1;
  ctx.services.provide(lazyV1, { ping: () => "pong" });
}
`);

const dev = (name) => ({ id: JSON.stringify(`@ann/${name}`), name: `./${name}/host.mjs`, extra: `  source: dev\n  path: ./${name}\n` });

async function host(files, names) {
  const space = workspace({ ...files, "plugins.yml": config(names.map(dev)) });
  const started = await startHost({ dir: space.dir });
  cleanup.push(space.remove, () => started.stop());
  await started.settle();
  return started;
}

const stateOf = (started, id) => started.status().find((plugin) => plugin.id === id);

test("a plugin that waits for a service stays unloaded until someone calls it, then answers that first call", async () => {
  globalThis.lazyApplied = 0;
  const started = await host(PROVIDER, ["lazy"]);
  const before = stateOf(started, "@ann/lazy");
  assert.equal(before.state, "dormant");
  assert.deepEqual(before.blocked, { by: "activation", conditions: ["service:ann.lazy/v1"] });
  assert.equal(globalThis.lazyApplied, 0, "its host code is not even imported");
  assert.equal(await started.serviceHub.invoke("ann.lazy/v1", "ping", null, { plugin: "someone" }), "pong");
  assert.equal(globalThis.lazyApplied, 1);
  const after = stateOf(started, "@ann/lazy");
  assert.equal(after.state, "running");
  assert.equal(after.activatedBy, "service:ann.lazy/v1");
  assert.equal(await started.serviceHub.invoke("ann.lazy/v1", "ping", null, { plugin: "someone" }), "pong");
  assert.equal(globalThis.lazyApplied, 1, "a second call does not start it again");
});

test("a plugin that injects the service wakes its provider", async () => {
  const consumer = lazyPlugin("needs", { inject: { required: ["ann.lazy/v1"] } }, `export const inject = ["ann.lazy/v1"];
export function apply() {
  globalThis.needsApplied = true;
}
`);
  const started = await host({ ...PROVIDER, ...consumer }, ["lazy", "needs"]);
  await until(() => stateOf(started, "@ann/needs")?.state === "running");
  assert.equal(stateOf(started, "@ann/lazy").state, "running");
  assert.equal(globalThis.needsApplied, true);
});

test("commands, windows and the plugin's own client part each wake the plugin they name", async () => {
  const commanded = lazyPlugin("cmd", { commands: [{ id: "go", title: { "zh-CN": "走", en: "Go" } }], activation: ["command:go"] }, `export function apply(ctx) {
  ctx.commands.register("go", () => "went");
}
`);
  const windowed = lazyPlugin("win", { client: { island: "host.mjs" }, activation: ["window:island"] }, "export function apply() {}\n");
  const called = lazyPlugin("rpc", { client: { settings: "host.mjs" }, activation: ["window:settings"] }, `export const inject = ["clients"];
export function apply(ctx) {
  ctx.clients.handle("hello", () => "hi");
}
`);
  const started = await host({ ...commanded, ...windowed, ...called }, ["cmd", "win", "rpc"]);
  for (const id of ["@ann/cmd", "@ann/win", "@ann/rpc"]) assert.equal(stateOf(started, id).state, "dormant", id);
  assert.equal(await started.serviceHub.invoke("commands/v1", "run", { plugin: "@ann/cmd", command: "go" }, {}), "went");
  assert.equal(stateOf(started, "@ann/cmd").activatedBy, "command:go");
  await started.activation.forWindow("island");
  assert.equal(stateOf(started, "@ann/win").state, "running");
  assert.equal(stateOf(started, "@ann/rpc").state, "dormant", "a different window does not wake it");
  assert.equal(await started.ctx.clients.call("@ann/rpc", "hello", null, "settings"), "hi");
  assert.equal(stateOf(started, "@ann/rpc").activatedBy, "client");
});

test("a dormant plugin stays out of active clients until woken, exposes dormantSlots metadata, and a disabled one appears in neither", async () => {
  const ui = lazyPlugin("ui", { client: { island: "host.mjs" }, slots: ["island.page/v1"], commands: [{ id: "go", title: { "zh-CN": "走", en: "Go" } }], activation: ["command:go"] }, `export const inject = ["clients"];
export function apply(ctx) {
  ctx.clients.handle("hello", () => "hi");
}
`);
  const off = lazyPlugin("off", { client: { island: "host.mjs" }, slots: ["island.page/v1"], activation: ["command:go"], commands: [{ id: "go", title: { "zh-CN": "走", en: "Go" } }] }, "export function apply() {}\n");
  const space = workspace({ ...ui, ...off, "plugins.yml": config([dev("ui"), { ...dev("off"), disabled: true }]) });
  const started = await startHost({ dir: space.dir });
  cleanup.push(space.remove, () => started.stop());
  await started.settle();
  await started.activation.forWindow("island");
  const plugins = () => started.clients().map((client) => client.plugin);
  assert.equal(stateOf(started, "@ann/ui").state, "dormant", "a window connecting does not wake a plugin that did not ask for it");
  assert.deepEqual(plugins(), []);
  assert.deepEqual(
    started.dormantSlots("island").map((entry) => entry.plugin),
    ["@ann/ui"],
  );
  assert.equal(await started.ctx.clients.call("@ann/ui", "hello", null, "island"), "hi");
  assert.equal(stateOf(started, "@ann/ui").activatedBy, "client");
  assert.deepEqual(plugins(), ["@ann/ui"]);
  assert.deepEqual(started.dormantSlots("island"), []);
});

test("extends: starts a plugin before the first call to another plugin's service, so that call already sees what it added", async () => {
  const owner = lazyPlugin("owner", { provides: ["ann.owner/v1"] }, `import { defineService } from "@fuyu/plugin-base/services";
const ownerV1 = defineService("ann.owner/v1", { methods: { sources: true }, events: {} });
export function apply(ctx) {
  const sources = [];
  ctx.provide("annSources", { add: (name) => sources.push(name) });
  ctx.services.provide(ownerV1, { sources: () => [...sources] });
}
`);
  const adder = lazyPlugin("adder", { activation: ["extends:ann.owner/v1"] }, `export const inject = ["annSources"];
export function apply(ctx) {
  ctx.annSources.add("adder");
}
`);
  const other = lazyPlugin("other", { activation: ["extends:ann.elsewhere/v1"] }, "export function apply() {}\n");
  const started = await host({ ...owner, ...adder, ...other }, ["owner", "adder", "other"]);
  assert.equal(stateOf(started, "@ann/adder").state, "dormant");
  assert.deepEqual(await started.serviceHub.invoke("ann.owner/v1", "sources", {}, {}), ["adder"], JSON.stringify(stateOf(started, "@ann/adder")));
  assert.equal(stateOf(started, "@ann/adder").activatedBy, "extends:ann.owner/v1");
  assert.equal(stateOf(started, "@ann/other").state, "dormant");
  assert.deepEqual(await started.serviceHub.invoke("ann.owner/v1", "sources", {}, {}), ["adder"], "a later call does not start it twice");
});

test("a scheduled plugin starts once its time comes", async () => {
  const scheduled = lazyPlugin("later", { activation: ["schedule:30m"] }, "export function apply() {}\n");
  mock.timers.enable({ apis: ["setTimeout"] });
  let started;
  try {
    started = await host(scheduled, ["later"]);
    assert.equal(stateOf(started, "@ann/later").state, "dormant");
    mock.timers.tick(29 * 60_000);
    assert.equal(started.activation.status("@ann/later"), null);
    mock.timers.tick(60_000);
    assert.equal(started.activation.status("@ann/later")?.activatedBy, "schedule:30m");
  } finally {
    mock.timers.reset();
  }
  await until(() => stateOf(started, "@ann/later").state === "running");
});

test("a plugin without conditions, or with startup, starts with the host as before", async () => {
  const plain = lazyPlugin("plain", {}, "export function apply() {}\n");
  const eager = lazyPlugin("eager", { provides: ["ann.lazy/v1"], activation: ["startup", "service:ann.lazy/v1"] }, "export function apply() {}\n");
  const started = await host({ ...plain, ...eager }, ["plain", "eager"]);
  assert.equal(stateOf(started, "@ann/plain").state, "running");
  assert.equal(stateOf(started, "@ann/eager").state, "running");
});

test("after the host is killed, a woken plugin sleeps again and wakes on the next call", async () => {
  const space = workspace({ ...PROVIDER, "plugins.yml": config([dev("lazy")]) });
  cleanup.push(space.remove);
  const script = fileURLToPath(new URL("./activation-child.mjs", import.meta.url));
  const run = async () => {
    const child = spawn(process.execPath, [script, space.dir], { stdio: ["pipe", "pipe", "pipe"], windowsHide: true });
    const closed = new Promise((resolve) => {
      child.once("close", resolve);
      child.once("error", resolve);
    });
    const lines = createInterface({ input: child.stdout });
    const stop = async () => {
      lines.close();
      child.stdin?.end();
      child.stdin?.destroy();
      if (child.exitCode === null && child.signalCode === null) child.kill("SIGKILL");
      child.stdout?.destroy();
      child.stderr?.destroy();
      await closed;
    };
    cleanup.push(stop);
    try {
      const line = await new Promise((resolve, reject) => {
        lines.once("line", (text) => {
          lines.close();
          resolve(JSON.parse(text));
        });
        child.once("error", reject);
        child.once("exit", (code) => reject(new Error(`the child exited with ${code}`)));
      });
      return line;
    } finally {
      await stop();
    }
  };
  const first = await run();
  const second = await run();
  for (const result of [first, second]) {
    assert.equal(result.before, "dormant");
    assert.equal(result.answer, "pong");
    assert.equal(result.after, "running");
  }
});

