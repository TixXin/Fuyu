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

async function host(files, names, extra = {}) {
  const space = workspace({ ...files, "plugins.yml": config(names.map(dev)) });
  const started = await startHost({ dir: space.dir, idleCheckMs: 3_600_000, ...extra });
  cleanup.push(space.remove, () => started.stop());
  await started.settle();
  let now = Date.now();
  started.unloading.now = () => now;
  started.activation.now = () => now;
  started.lifecycle.now = () => now;
  return { started, later: (ms) => (now += ms), now: () => now };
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

test("ctx.lifecycle onSuspend and onResume round-trip closure state across idle unload (sync and async)", async () => {
  const stateful = plugin(
    "stateful",
    { provides: ["ann.stateful/v1"], activation: ["service:ann.stateful/v1"], idleUnload: "5m" },
    `import { defineService } from "@fuyu/plugin-base/services";
const definition = defineService("ann.stateful/v1", { methods: { get: true, set: true, skipNext: true }, events: {} });
export function apply(ctx) {
  let state = { count: 0, label: "fresh", resumed: null };
  let skip = false;
  ctx.lifecycle.onResume(async (saved, info) => {
    await new Promise((resolve) => setTimeout(resolve, 10));
    state = { count: saved.count, label: saved.label, resumed: { reason: info.reason, suspendedAt: info.suspendedAt, resumedAt: info.resumedAt } };
  });
  ctx.lifecycle.onSuspend(async (context) => {
    await new Promise((resolve) => setTimeout(resolve, 10));
    if (skip) return undefined;
    return { count: state.count, label: \`\${state.label}@\${context.idleMinutes}m\` };
  });
  ctx.services.provide(definition, {
    get: () => state,
    set: ({ count, label }) => {
      state = { ...state, count, label };
      return state;
    },
    skipNext: () => {
      skip = true;
      return true;
    },
  });
}
`,
  );
  const { started, later } = await host(stateful, ["stateful"]);
  assert.equal(stateOf(started, "@ann/stateful").state, "dormant");
  await started.serviceHub.invoke("ann.stateful/v1", "set", { count: 7, label: "warm" }, {});
  later(6 * MINUTE);
  assert.deepEqual(started.unloading.check(), ["@ann/stateful"]);
  await started.settle();
  assert.equal(stateOf(started, "@ann/stateful").state, "dormant");
  assert.ok(started.lifecycle.snapshotOf("@ann/stateful")?.bytes > 0);
  later(2 * MINUTE);
  const restored = await started.serviceHub.invoke("ann.stateful/v1", "get", {}, {});
  assert.equal(restored.count, 7);
  assert.equal(restored.label, "warm@5m");
  assert.equal(restored.resumed.reason, "idle");
  assert.equal(restored.resumed.resumedAt - restored.resumed.suspendedAt, 2 * MINUTE);
  assert.equal(started.lifecycle.snapshotOf("@ann/stateful"), null);

  await started.serviceHub.invoke("ann.stateful/v1", "skipNext", {}, {});
  later(6 * MINUTE);
  assert.deepEqual(started.unloading.check(), ["@ann/stateful"]);
  await started.settle();
  assert.equal(started.lifecycle.snapshotOf("@ann/stateful"), null);
  const fresh = await started.serviceHub.invoke("ann.stateful/v1", "get", {}, {});
  assert.deepEqual({ count: fresh.count, label: fresh.label, resumed: fresh.resumed }, { count: 0, label: "fresh", resumed: null });
});

test("onSuspend errors, timeouts, circular values, and oversized snapshots never block idle unloading", async () => {
  const broken = (name, body) =>
    plugin(
      name,
      { provides: [`ann.${name}/v1`], activation: [`service:ann.${name}/v1`], idleUnload: "5m" },
      `import { defineService } from "@fuyu/plugin-base/services";
const definition = defineService("ann.${name}/v1", { methods: { ping: true }, events: {} });
export function apply(ctx) {
  let resumed = false;
  ctx.lifecycle.onResume(() => { resumed = true; });
  ctx.lifecycle.onSuspend(${body});
  ctx.services.provide(definition, { ping: () => ({ resumed }) });
}
`,
    );
  const files = {
    ...broken("throws", '() => { throw new Error("boom"); }'),
    ...broken("rejects", 'async () => { throw new Error("async boom"); }'),
    ...broken("slow", "() => new Promise(() => {})"),
    ...broken("big", '() => ({ blob: "x".repeat(400) })'),
    ...broken("cycle", "() => { const a = {}; a.self = a; return a; }"),
  };
  const names = ["throws", "rejects", "slow", "big", "cycle"];
  const { started, later } = await host(files, names, { suspendTimeoutMs: 50, maxSnapshotBytes: 128 });
  for (const name of names) {
    assert.deepEqual(await started.serviceHub.invoke(`ann.${name}/v1`, "ping", {}, {}), { resumed: false });
  }
  later(6 * MINUTE);
  assert.deepEqual(started.unloading.check().sort(), names.map((name) => `@ann/${name}`).sort());
  await started.settle();
  for (const name of names) {
    assert.equal(stateOf(started, `@ann/${name}`).state, "dormant", `${name} must still unload`);
    assert.equal(started.lifecycle.snapshotOf(`@ann/${name}`), null, `${name} must not keep invalid snapshot`);
    assert.deepEqual(await started.serviceHub.invoke(`ann.${name}/v1`, "ping", {}, {}), { resumed: false });
  }
});

test("activity during async onSuspend cancels the unload instead of killing an in-flight wake", async () => {
  const race = plugin(
    "race",
    { provides: ["ann.race/v1"], activation: ["service:ann.race/v1"], idleUnload: "5m" },
    `import { defineService } from "@fuyu/plugin-base/services";
const definition = defineService("ann.race/v1", { methods: { ping: true }, events: {} });
export function apply(ctx) {
  ctx.lifecycle.onSuspend(() => new Promise((resolve) => { globalThis.releaseRaceSuspend = () => resolve({ ok: true }); }));
  ctx.services.provide(definition, { ping: () => "alive" });
}
`,
  );
  const { started, later } = await host(race, ["race"], { suspendTimeoutMs: 5_000 });
  assert.equal(await started.serviceHub.invoke("ann.race/v1", "ping", {}, {}), "alive");
  later(6 * MINUTE);
  assert.deepEqual(started.unloading.check(), ["@ann/race"]);
  assert.equal(await started.serviceHub.invoke("ann.race/v1", "ping", {}, {}), "alive");
  globalThis.releaseRaceSuspend();
  await started.settle();
  assert.equal(stateOf(started, "@ann/race").state, "running");
  assert.equal(started.lifecycle.snapshotOf("@ann/race"), null);
});

test("IdleUnload keeps a plugin loaded while one of its CommandViews is open and unloads after it closes", async () => {
  const viewer = plugin(
    "viewer",
    {
      commands: [{ id: "browse", title: { "zh-CN": "浏览", en: "Browse" }, mode: "view" }],
      activation: ["command:browse"],
      idleUnload: "5m",
    },
    `export function apply(ctx) {
  ctx.commands.view("browse", ({ query }) => ({
    type: "list",
    sections: [{ items: [{ id: "1", title: query || "Item" }] }],
  }));
  ctx.commands.onAction("browse", () => ({ message: "ok" }));
}
`,
  );
  const { started, later } = await host(viewer, ["viewer"]);
  assert.equal(stateOf(started, "@ann/viewer").state, "dormant");
  const opened = await started.commands.views.view({ plugin: "@ann/viewer", command: "browse", query: "hi" });
  assert.equal(stateOf(started, "@ann/viewer").state, "running");
  const entry = [...started.ctx.loader.entries()].find((item) => item.options.id === "@ann/viewer");
  later(30 * MINUTE);
  assert.equal(started.unloading.keeps(entry), "view");
  assert.deepEqual(started.unloading.check(), []);
  assert.deepEqual(await started.commands.views.action({ plugin: "@ann/viewer", command: "browse", viewId: opened.viewId, action: "open", item: { id: "1" } }), { message: "ok" });
  assert.deepEqual(started.commands.views.closeView({ viewId: opened.viewId }), { closed: true });
  assert.equal(started.unloading.keeps(entry), null);
  later(4 * MINUTE);
  assert.deepEqual(started.unloading.check(), [], "closing the view reset the idle clock");
  later(2 * MINUTE);
  assert.deepEqual(started.unloading.check(), ["@ann/viewer"]);
  await started.settle();
  assert.equal(stateOf(started, "@ann/viewer").state, "dormant");
  const reopened = await started.commands.views.view({ plugin: "@ann/viewer", command: "browse", query: "again" });
  assert.equal(reopened.view.sections[0].items[0].title, "again");
  assert.equal(stateOf(started, "@ann/viewer").state, "running");
  started.commands.views.closeView({ viewId: reopened.viewId });
});
