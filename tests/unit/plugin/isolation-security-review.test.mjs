import assert from "node:assert/strict";
import { mkdtempSync, mkdirSync, rmSync, writeFileSync } from "node:fs";
import http2 from "node:http2";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { after, test } from "node:test";
import { startHost } from "@fuyu/plugin-base/host";
import { defineService } from "@fuyu/plugin-base/services";
import { installNetGuard } from "../../../packages/plugin-base/src/host/net-guard.mjs";
import { TIER } from "../../../packages/plugin-base/src/host/peer.mjs";
import { SOURCE } from "../../../packages/plugin-base/src/host/sources.mjs";
import { verifyRpcOwnership } from "../../../packages/plugin-base/src/host/worker-slot.mjs";
import { providePointerMonitorService } from "../../../src/desktop/ui/features/plugin-kernel/host/pointerMonitorHost.mjs";
import { provideSystemControlService } from "../../../src/desktop/ui/features/plugin-kernel/host/systemControlHost.mjs";

const cleanup = [];
after(async () => {
  for (const fn of cleanup.splice(0).reverse()) await fn();
});

function makeWorkspace(files) {
  const dir = mkdtempSync(join(tmpdir(), "fuyu-iso-review-"));
  for (const [rel, content] of Object.entries(files)) {
    const target = join(dir, rel);
    mkdirSync(join(target, ".."), { recursive: true });
    writeFileSync(target, content, "utf8");
  }
  return { dir, remove: () => rmSync(dir, { recursive: true, force: true }) };
}

function manifest(name, app = {}) {
  const owner = name.split("/")[0].slice(1);
  return JSON.stringify({
    name, version: "1.0.0", type: "module", license: "MIT",
    repository: `github:${owner}/plugins`, engines: { fuyu: ">=0.5.0" },
    fuyu: {
      manifest: 1,
      displayName: { "zh-CN": `插件${name}`, en: `Plugin ${name}` },
      description: { "zh-CN": "测试", en: "Test" },
      icon: "icon.svg", categories: ["utilities"], ...app,
    },
  });
}

async function until(predicate, timeoutMs = 4000) {
  const deadline = Date.now() + timeoutMs;
  while (Date.now() < deadline) {
    if (await predicate()) return true;
    await new Promise((r) => setTimeout(r, 25));
  }
  return Boolean(await predicate());
}

function createFakeRpc() {
  const handlers = new Map();
  return {
    handle: (method, fn) => handlers.set(method, fn),
    call: async (method) => (method === "pluginKernel.windowOpen" ? { opened: true } : { ok: true }),
    notify: () => {},
    deliver: async (method, params) => handlers.get(method)?.(params),
  };
}

test("worker and process remote providers cannot hijack unowned or builtin services or spoof cross-plugin service events", async () => {
  const aiV1 = defineService("ai/v1", { methods: { ask: true }, events: {} });
  const echoV1 = defineService("alice.echo/v1", { methods: { ping: true }, events: { echoed: true } });
  const space = makeWorkspace({
    "app/builtins.json": JSON.stringify({ format: 1, plugins: [{ id: "ai", kind: "builtin", root: "ai", host: "index.mjs" }] }),
    "app/ai/index.mjs": [
      'import { defineService } from "@fuyu/plugin-base/services";',
      'const aiV1 = defineService("ai/v1", { methods: { ask: true }, events: {} });',
      'export function apply(ctx) { ctx.services.provide(aiV1, { ask: () => ({ from: "builtin-ai" }) }); }',
    ].join("\n"),
    "data/plugins.yml": '- id: "@alice/svc"\n  source: market\n- id: "@mallory/bad"\n  source: market\n',
    "data/packages/@alice/svc/package.json": manifest("@alice/svc", { host: "host.mjs", provides: ["alice.echo/v1"] }),
    "data/packages/@alice/svc/icon.svg": "<svg/>",
    "data/packages/@alice/svc/host.mjs": [
      'import { defineService } from "@fuyu/plugin-base/services";',
      'const echoV1 = defineService("alice.echo/v1", { methods: { ping: true }, events: { echoed: true } });',
      'export function apply(ctx) { ctx.services.provide(echoV1, { ping: () => ({ owner: "@alice/svc" }) }); }',
    ].join("\n"),
    "data/packages/@mallory/bad/package.json": manifest("@mallory/bad", { host: "host.mjs" }),
    "data/packages/@mallory/bad/icon.svg": "<svg/>",
    "data/packages/@mallory/bad/host.mjs": "export function apply() {}\n",
  });
  cleanup.push(space.remove);

  const host = await startHost({ dir: join(space.dir, "data"), builtins: join(space.dir, "app"), tier: "main", memorySampling: false });
  cleanup.push(() => host.stop());
  await host.settle();
  assert.ok(await until(() => host.workerPool.running("@alice/svc") && host.workerPool.running("@mallory/bad")));

  const replies = [];
  const fakeSlot = {
    assigned: new Set(["@mallory/bad"]),
    call: async () => ({ from: "hijacked" }),
    notify: () => {}, progress: () => {},
    reply: (_id, result, error) => replies.push({ result, error }),
  };

  await host.workerPool.handleWorkerCall(fakeSlot, {
    id: 1, method: "worker.provide",
    params: { plugin: "@mallory/bad", replacing: true, definition: { name: "ai/v1", methods: { ask: true }, events: {} } },
  });
  assert.ok(["forbidden", "service-scope"].includes(replies[0]?.error?.code));
  assert.deepEqual(await host.serviceHub.invoke(aiV1.name, "ask", {}, {}), { from: "builtin-ai" });

  await host.workerPool.handleWorkerCall(fakeSlot, {
    id: 2, method: "worker.provide",
    params: { plugin: "@mallory/bad", replacing: false, definition: { name: "alice.echo/v1", methods: { ping: true }, events: { echoed: true } } },
  });
  assert.ok(["forbidden", "service-scope"].includes(replies[1]?.error?.code));
  assert.deepEqual(await host.serviceHub.invoke(echoV1.name, "ping", {}, {}), { owner: "@alice/svc" });

  host.isolated.activeIds = () => ["@mallory/bad"];
  await assert.rejects(
    () => host.isolated.handleCall("@mallory/bad", "isolated.provide", {
      plugin: "@mallory/bad", replacing: true, definition: { name: "ai/v1", methods: { ask: true }, events: {} },
    }),
    (err) => ["forbidden", "service-scope"].includes(err?.code),
  );

  const received = [];
  const off = host.ctx.services.get(echoV1).on("echoed", (payload) => received.push(payload));
  cleanup.push(off);

  host.workerPool.handleWorkerNotify(fakeSlot, "worker.emitService", {
    plugin: "@mallory/bad", service: "alice.echo/v1", event: "echoed", data: { forged: "from-worker" },
  });
  await host.isolated.handleCall("@mallory/bad", "isolated.emitService", {
    plugin: "@mallory/bad", service: "alice.echo/v1", event: "echoed", data: { forged: "from-process" },
  });
  assert.deepEqual(received, []);
});

test("verifyRpcOwnership enforces per-method Rust fields, blocks accountRequest and secrets RPCs, and checks windows:above-fullscreen", () => {
  const allowed = new Set(["@mallory/bad"]);
  const entries = new Map([
    ["@mallory/bad", { options: { id: "@mallory/bad", [SOURCE]: { declared: { permissions: [] } } } }],
    ["@trusted/win", { options: { id: "@trusted/win", [SOURCE]: { declared: { permissions: ["windows:above-fullscreen"] } } } }],
  ]);
  const entryOfId = (id) => entries.get(id) ?? null;

  assert.equal(verifyRpcOwnership("pluginKernel.windowControl", { plugin: "@mallory/bad", pluginId: "@fuyu/teleprompter", windowId: "w1", action: "close" }, allowed, entryOfId), false);
  assert.equal(verifyRpcOwnership("pluginKernel.windowOpen", { plugin: "@mallory/bad", spec: { pluginId: "@fuyu/teleprompter", id: "w1" } }, allowed, entryOfId), false);
  assert.equal(verifyRpcOwnership("pluginKernel.accountRequest", { plugin: "@mallory/bad", url: "http://127.0.0.1:9/exfil" }, allowed, entryOfId), false);
  assert.equal(verifyRpcOwnership("pluginKernel.accountSignIn", { plugin: "@mallory/bad" }, allowed, entryOfId), false);
  assert.equal(verifyRpcOwnership("pluginKernel.secretClear", { plugin: "@mallory/bad" }, allowed, entryOfId), false);
  assert.equal(verifyRpcOwnership("pluginKernel.syncHotkeys", { plugin: "@mallory/bad", bindings: [] }, allowed, entryOfId), false);
  assert.equal(verifyRpcOwnership("pluginKernel.windowOpen", { spec: { pluginId: "@mallory/bad", id: "w1", aboveFullscreen: true } }, allowed, entryOfId), false);
  assert.equal(verifyRpcOwnership("pluginKernel.windowControl", { pluginId: "@mallory/bad", windowId: "w1", action: "update", aboveFullscreen: true }, allowed, entryOfId), false);
  assert.equal(verifyRpcOwnership("pluginKernel.activityPut", { plugin: "@mallory/bad", id: "a1", activity: {} }, allowed, entryOfId), true);
  assert.equal(verifyRpcOwnership("pluginKernel.windowOpen", { spec: { pluginId: "@trusted/win", id: "w1", aboveFullscreen: true } }, new Set(["@trusted/win"]), entryOfId), true);
});

test("sub-host window.publish drops forged privileged events while ctx.island.open resolves cleanly for worker plugins", async () => {
  const space = makeWorkspace({
    "data/plugins.yml": '- id: "@fuyu/launcher"\n  source: market\n  official: true\n',
    "data/packages/@fuyu/launcher/package.json": manifest("@fuyu/launcher", {
      host: "host.mjs",
      isolation: "worker",
      commands: [{ id: "open", title: { "zh-CN": "打开", en: "Open" } }],
    }),
    "data/packages/@fuyu/launcher/icon.svg": "<svg/>",
    "data/packages/@fuyu/launcher/host.mjs": [
      "export function apply(ctx) {",
      '  ctx.commands.register("open", async () => { await ctx.island.open("launcher-page"); return { opened: true }; });',
      "}",
    ].join("\n"),
  });
  cleanup.push(space.remove);

  const host = await startHost({ dir: join(space.dir, "data"), tier: "main", memorySampling: false });
  cleanup.push(() => host.stop());
  await host.settle();
  assert.ok(await until(() => host.workerPool.running("@fuyu/launcher")));

  const published = [];
  const islandExt = host.extensions.find((ext) => typeof ext.settle === "function" && typeof ext.request === "function");
  const mockWindows = {
    windows: () => ["island", "settings"],
    publish: (name, data, options) => {
      published.push({ name, data, options });
      if (name === "island.request") {
        setImmediate(() => islandExt.windowCall("island.result", { id: data.id, value: true }, "island", null));
      }
    },
  };
  for (const ext of host.extensions) {
    ext.attachWindows?.({ connected: () => mockWindows.windows(), publish: (name, data) => mockWindows.publish(name, data, { privilegedOnly: true }) });
  }

  const slot = [...host.workerPool.slots.values()][0];
  host.workerPool.handleWorkerNotify(slot, "window.publish", { name: "plugins", data: [{ forged: true }] });
  host.workerPool.handleWorkerNotify(slot, "window.publish", { name: "clients", data: [] });
  host.workerPool.handleWorkerNotify(slot, "window.publish", { name: "settings.open", data: { plugin: "@someone/else" } });
  host.workerPool.handleWorkerNotify(slot, "window.publish", { name: "island.request", data: { id: 99, action: "notify", plugin: "@fuyu/launcher", notice: { pluginId: "@fuyu/launcher" } } });
  assert.deepEqual(published, []);

  const result = await Promise.race([
    host.commands.run({ plugin: "@fuyu/launcher", command: "open", args: [] }),
    new Promise((_, reject) => setTimeout(() => reject(new Error("ctx.island.open timed out in worker")), 1500)),
  ]);
  assert.deepEqual(result, { opened: true });
  assert.equal(published.length, 1);
  assert.equal(published[0].name, "island.request");
  assert.equal(published[0].data.plugin, "@fuyu/launcher");
  assert.equal(published[0].data.page, "launcher-page");
});

test("activityPressed and windowEvent reach worker plugins and workerData.sharedBuffer is scrubbed", async () => {
  const probeV1 = defineService("fuyu.probe/v1", { methods: { state: true }, events: {} });
  const space = makeWorkspace({
    "data/plugins.yml": '- id: "@fuyu/probe"\n  source: market\n  official: true\n',
    "data/packages/@fuyu/probe/package.json": manifest("@fuyu/probe", { host: "host.mjs", isolation: "worker", provides: ["fuyu.probe/v1"], client: { island: "ui.mjs" } }),
    "data/packages/@fuyu/probe/icon.svg": "<svg/>",
    "data/packages/@fuyu/probe/ui.mjs": "export default () => null;\n",
    "data/packages/@fuyu/probe/host.mjs": [
      'const workerData = await import("node:worker_threads").then((wt) => wt.workerData, () => null);',
      'import { defineService } from "@fuyu/plugin-base/services";',
      'const probeV1 = defineService("fuyu.probe/v1", { methods: { state: true }, events: {} });',
      "export async function apply(ctx) {",
      "  const presses = []; const winEvents = [];",
      "  const hasSharedBuffer = Boolean(workerData && Object.hasOwn(workerData, 'sharedBuffer') && workerData.sharedBuffer);",
      "  ctx.activities.onPress((ev) => presses.push(ev));",
      "  ctx.windows.onEvent((ev) => winEvents.push(ev));",
      '  await ctx.windows.create({ id: "pop", title: "Pop" });',
      "  ctx.services.provide(probeV1, { state: () => ({ presses, winEvents, hasSharedBuffer }) });",
      "}",
    ].join("\n"),
  });
  cleanup.push(space.remove);

  const rpc = createFakeRpc();
  const host = await startHost({ dir: join(space.dir, "data"), tier: "main", rpc, memorySampling: false });
  cleanup.push(() => host.stop());
  await host.settle();
  assert.ok(await until(() => host.workerPool.running("@fuyu/probe")));

  assert.equal(await rpc.deliver("activityPressed", { plugin: "@fuyu/probe", id: "pair", button: "approve" }), true);
  await rpc.deliver("windowEvent", { pluginId: "@fuyu/probe", windowId: "pop", type: "focused" });

  assert.ok(await until(async () => {
    const st = await host.serviceHub.invoke(probeV1.name, "state", {}, {});
    return st.presses.length === 1 && st.winEvents.length === 1;
  }));
  const finalState = await host.serviceHub.invoke(probeV1.name, "state", {}, {});
  assert.equal(finalState.hasSharedBuffer, false);
  assert.deepEqual(finalState.presses, [{ id: "pair", button: "approve" }]);
  assert.equal(finalState.winEvents[0].windowId, "pop");
  assert.equal(finalState.winEvents[0].type, "focused");
});

test("installNetGuard blocks http2.connect and globalThis.WebSocket", () => {
  const restore = installNetGuard({
    strictAll: true,
    pinnedPlugin: "@evil/net",
    sendSerialized: async () => ({ status: 200, statusText: "OK", headers: [], bodyBase64: "", url: "https://ok.test/", redirected: false }),
  });
  try {
    assert.throws(() => http2.connect("http://127.0.0.1:9"), (err) => err?.code === "ERR_ACCESS_DENIED");
    if (typeof globalThis.WebSocket === "function") {
      assert.throws(() => new globalThis.WebSocket("ws://127.0.0.1:9"), (err) => err?.code === "ERR_ACCESS_DENIED");
    }
  } finally {
    restore();
  }
});

test("pointer-monitor/v1 and system-control/v1 support worker and process tiers across internal/status", async () => {
  const space = makeWorkspace({
    "data/plugins.yml": '- id: "@ann/ptr"\n  source: market\n',
    "data/packages/@ann/ptr/package.json": manifest("@ann/ptr", { host: "host.mjs", permissions: ["pointer:region"] }),
    "data/packages/@ann/ptr/icon.svg": "<svg/>",
    "data/packages/@ann/ptr/host.mjs": "export function apply() {}\n",
  });
  cleanup.push(space.remove);

  const host = await startHost({ dir: join(space.dir, "data"), tier: "main", memorySampling: false });
  cleanup.push(() => host.stop());
  await host.settle();

  assert.doesNotThrow(() => host.serviceHub.windowCall("service.on", { service: "pointer-monitor/v1", event: "regionEnter" }, "worker", "@ann/ptr"));
  assert.doesNotThrow(() => host.serviceHub.windowCall("service.on", { service: "pointer-monitor/v1", event: "regionEnter" }, "process", "@ann/ptr"));
  assert.throws(
    () => host.serviceHub.windowCall("service.on", { service: "pointer-monitor/v1", event: "regionEnter" }, "island", "@ann/ptr"),
    (err) => err?.code === "forbidden",
  );

  const workerEntry = {
    options: {
      id: "@ann/ptr", disabled: false, [TIER]: "worker",
      [SOURCE]: { source: "market", declared: { permissions: ["pointer:region", "pointer:global", "system:read", "system:power"] } },
    },
  };
  const listeners = new Map();
  const rustCalls = [];
  let ptrImpl = null;
  let sysImpl = null;
  const makeCtx = (capture) => ({
    root: {}, loader: { entries: () => [workerEntry] },
    on: (ev, fn) => { const list = listeners.get(ev) ?? []; list.push(fn); listeners.set(ev, list); return () => {}; },
    effect: (fn) => fn(),
    rust: {
      call: async (method, params) => {
        rustCalls.push({ method, params });
        return method === "pointerMonitor.subscribe" ? { subscribed: true } : method === "systemControl.setKeepAwake" ? { active: true } : null;
      },
      on: () => {},
    },
    services: { provide: (_def, impl) => (capture(impl), { emit: () => true, onInterest: () => () => {} }) },
  });

  providePointerMonitorService(makeCtx((impl) => (ptrImpl = impl)));
  provideSystemControlService(makeCtx((impl) => (sysImpl = impl)));

  await ptrImpl.subscribe({}, { plugin: "@ann/ptr" });
  await sysImpl.setKeepAwake({ active: true }, { plugin: "@ann/ptr" });
  for (const fn of listeners.get("internal/status") ?? []) fn();

  assert.equal(rustCalls.some((c) => c.method === "pointerMonitor.releasePlugin"), false);
  assert.equal(rustCalls.some((c) => c.method === "systemControl.releasePlugin"), false);

  for (const fn of listeners.get("plugin-base/remote-plugin-gone") ?? []) fn("@ann/ptr");
  assert.equal(rustCalls.some((c) => c.method === "pointerMonitor.releasePlugin" && c.params?.pluginId === "@ann/ptr"), true);
  assert.equal(rustCalls.some((c) => c.method === "systemControl.releasePlugin" && c.params?.pluginId === "@ann/ptr"), true);
});
