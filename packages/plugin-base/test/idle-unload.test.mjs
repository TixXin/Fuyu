import assert from "node:assert/strict";
import { after, test } from "node:test";
import { startHost } from "@fuyu/plugin-base/host";
import { config, until, workspace } from "./workspace.mjs";

const cleanup = [];
after(async () => {
  for (const step of cleanup.reverse()) await step();
});

const MINUTE = 60_000;

function plugin(name, app, host) {
  return {
    [`${name}/package.json`]: JSON.stringify({
      name: `@ann/${name}`,
      version: "1.0.0",
      type: "module",
      license: "MIT",
      repository: "github:ann/plugins",
      engines: { fuyu: ">=0.5.0" },
      fuyu: { manifest: 1, displayName: { "zh-CN": name, en: name }, description: { "zh-CN": "闲置", en: "Idle" }, icon: "icon.png", categories: ["utilities"], host: "host.mjs", ...app },
    }),
    [`${name}/host.mjs`]: host,
  };
}

const provider = (name, extra = "") =>
  plugin(name, { provides: [`ann.${name}/v1`], activation: [`service:ann.${name}/v1`], idleUnload: "5m" }, `import { defineService } from "@fuyu/plugin-base/services";
const definition = defineService("ann.${name}/v1", { methods: { ping: true, slow: true }, events: { changed: true } });
let loads = 0;
export function apply(ctx) {
  loads += 1;
  const cache = { applied: (globalThis.idleApplied ??= {}) };
  cache.applied["${name}"] = (cache.applied["${name}"] ?? 0) + 1;
  ctx.services.provide(definition, { ping: () => ({ loads }), slow: () => new Promise((resolve) => { globalThis.idleRelease = resolve; }) });
  ${extra}
}
`);

const dev = (name) => ({ id: JSON.stringify(`@ann/${name}`), name: `./${name}/host.mjs`, extra: `  source: dev\n  path: ./${name}\n` });

async function host(files, names) {
  const space = workspace({ ...files, "plugins.yml": config(names.map(dev)) });
  const started = await startHost({ dir: space.dir, idleCheckMs: 3_600_000 });
  cleanup.push(space.remove, () => started.stop());
  await started.settle();
  let now = Date.now();
  started.unloading.now = () => now;
  started.activation.now = () => now;
  return { started, later: (ms) => (now += ms) };
}

const stateOf = (started, id) => started.status().find((item) => item.id === id);

test("a plugin with idleUnload goes back to sleep after that long unused, and the next call starts it again", async () => {
  const { started, later } = await host(provider("nap"), ["nap"]);
  assert.equal(stateOf(started, "@ann/nap").state, "dormant");
  assert.deepEqual(await started.serviceHub.invoke("ann.nap/v1", "ping", {}, {}), { loads: 1 });
  later(4 * MINUTE);
  assert.deepEqual(await started.serviceHub.invoke("ann.nap/v1", "ping", {}, {}), { loads: 1 });
  later(4 * MINUTE);
  assert.deepEqual(started.unloading.check(), [], "the call four minutes in reset the clock");
  later(2 * MINUTE);
  assert.deepEqual(started.unloading.check(), ["@ann/nap"]);
  await started.settle();
  const slept = stateOf(started, "@ann/nap");
  assert.equal(slept.state, "dormant");
  assert.equal(typeof slept.unloadedAt, "number");
  assert.equal(slept.usage?.services ?? 0, 0);
  assert.deepEqual(await started.serviceHub.invoke("ann.nap/v1", "ping", {}, {}), { loads: 2 }, "the module stays loaded, so its top-level state carries over");
  assert.equal(globalThis.idleApplied.nap, 2);
  assert.equal(stateOf(started, "@ann/nap").state, "running");
  assert.equal(stateOf(started, "@ann/nap").unloadedAt, undefined);
});

test("a plugin stays loaded while a call is running, a timer is on, a window watches it or a running plugin injects its service", async () => {
  const user = plugin("user", { inject: { required: ["ann.used/v1"] } }, 'export const inject = ["ann.used/v1"];\nexport function apply() {}\n');
  const files = { ...provider("busy"), ...provider("timed", "ctx.setInterval(() => {}, 3_600_000);"), ...provider("watched"), ...provider("used"), ...user };
  const { started, later } = await host(files, ["busy", "timed", "watched", "used", "user"]);
  assert.ok(await until(() => stateOf(started, "@ann/user").state === "running"), "the plugin that injects it woke it");
  const slow = started.serviceHub.invoke("ann.busy/v1", "slow", {}, {});
  await started.serviceHub.invoke("ann.timed/v1", "ping", {}, {});
  await started.serviceHub.invoke("ann.watched/v1", "ping", {}, {});
  started.serviceHub.windowCall("service.on", { service: "ann.watched/v1", event: "changed" }, "island", null);
  later(30 * MINUTE);
  assert.deepEqual(started.unloading.check(), []);
  assert.deepEqual(
    ["busy", "timed", "watched", "used"].map((name) => started.unloading.keeps([...started.ctx.loader.entries()].find((entry) => entry.options.id === `@ann/${name}`))),
    ["busy", "timers", "watched", "needed"],
  );
  globalThis.idleRelease();
  await slow;
  started.serviceHub.windowCall("service.off", { service: "ann.watched/v1", event: "changed" }, "island", null);
  later(30 * MINUTE);
  assert.deepEqual(started.unloading.check().sort(), ["@ann/busy", "@ann/watched"]);
});

test("plugins without idleUnload, or that start with the app, are never unloaded", async () => {
  const eager = plugin("eager", { idleUnload: "5m" }, "export function apply() {}\n");
  const lazy = plugin("plain", { provides: ["ann.plain/v1"], activation: ["service:ann.plain/v1"] }, `import { defineService } from "@fuyu/plugin-base/services";
export function apply(ctx) {
  ctx.services.provide(defineService("ann.plain/v1", { methods: { ping: true }, events: {} }), { ping: () => "pong" });
}
`);
  const { started, later } = await host({ ...eager, ...lazy }, ["eager", "plain"]);
  await started.serviceHub.invoke("ann.plain/v1", "ping", {}, {});
  later(25 * 60 * MINUTE);
  assert.deepEqual(started.unloading.check(), []);
  assert.equal(stateOf(started, "@ann/eager").state, "running");
  assert.equal(stateOf(started, "@ann/plain").state, "running");
});
