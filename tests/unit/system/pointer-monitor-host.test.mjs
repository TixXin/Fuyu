import assert from "node:assert/strict";
import { test } from "node:test";
import { providePointerMonitorService } from "../../../src/desktop/ui/features/device-events/host/pointerMonitorHost.mjs";

const SOURCE = Symbol.for("fuyu.plugin-source");
const TIER = Symbol.for("fuyu.plugin-tier");

function createFakeHost(entries, rustHandlers = {}) {
  const calls = [];
  const emitted = [];
  const rustListeners = new Map();
  const statusListeners = [];
  const cleanups = [];
  let providedImpl = null;

  const ctx = {
    root: {},
    loader: {
      entries: () => entries,
    },
    on: (event, fn) => {
      if (event === "internal/status") statusListeners.push(fn);
      return () => {
        const idx = statusListeners.indexOf(fn);
        if (idx >= 0) statusListeners.splice(idx, 1);
      };
    },
    effect: (fn) => {
      const stop = fn();
      if (typeof stop === "function") cleanups.push(stop);
      return stop;
    },
    rust: {
      call: async (method, params) => {
        calls.push({ method, params });
        if (rustHandlers[method]) return rustHandlers[method](params);
        return null;
      },
      on: (event, fn) => {
        rustListeners.set(event, fn);
      },
    },
    services: {
      provide: (_def, impl) => {
        providedImpl = impl;
        return {
          emit: (event, data, targetPlugin) => {
            emitted.push({ event, data, targetPlugin });
          },
        };
      },
    },
  };

  providePointerMonitorService(ctx);
  return {
    impl: providedImpl,
    calls,
    emitted,
    emitRust: (event, payload) => rustListeners.get(event)?.(payload),
    triggerStatus: () => statusListeners.forEach((fn) => fn()),
    dispose: () => cleanups.forEach((stop) => stop()),
  };
}

function makeEntry(id, { permissions = [], source = "market", tier = "main", active = true } = {}) {
  return {
    fork: active ? {} : null,
    options: {
      id,
      permissions,
      disabled: !active,
      [TIER]: tier,
      [SOURCE]: { source, declared: { permissions } },
    },
  };
}

test("pointer-monitor/v1 enforces host-only access, blocks restricted plugins and undeclared scopes", async () => {
  const entries = [
    makeEntry("@a/hover", { permissions: ["pointer:region"] }),
    makeEntry("@b/cursor", { permissions: ["pointer:global"] }),
    makeEntry("@c/noperm", { permissions: [] }),
    makeEntry("@d/hand", { permissions: ["pointer:region", "pointer:global"], tier: "restricted" }),
  ];
  const host = createFakeHost(entries, {
    "pointerMonitor.grantStatus": ({ pluginId }) =>
      pluginId === "@a/hover" ? { region: true, global: false, osReady: true } : { region: false, global: true, osReady: true },
    "pointerMonitor.setRegions": ({ regions }) => ({ count: regions.length }),
    "pointerMonitor.subscribe": ({ throttleMs }) => ({ active: true, throttleMs: throttleMs ?? 33 }),
    "pointerMonitor.unsubscribe": () => ({ cleared: true }),
    "pointerMonitor.releasePlugin": () => ({ cleared: true }),
  });

  const permsA = await host.impl.permissions(null, { plugin: "@a/hover" });
  assert.deepEqual(permsA, {
    declared: { region: true, global: false },
    granted: { region: true, global: false },
    osReady: true,
  });

  const restrictedPerms = await host.impl.permissions(null, { plugin: "@d/hand", window: "peer" });
  assert.deepEqual(restrictedPerms.granted, { region: false, global: false });

  await assert.rejects(() => host.impl.subscribe({}, { plugin: "@a/hover" }), { code: "permission-undeclared" });
  await assert.rejects(
    () => host.impl.setRegions({ regions: [{ id: "r1", x: 0, y: 0, width: 10, height: 10 }] }, { plugin: "@c/noperm" }),
    { code: "permission-undeclared" },
  );
  await assert.rejects(() => host.impl.subscribe({}, { plugin: "@d/hand" }), { code: "forbidden" });
  await assert.rejects(() => host.impl.subscribe({}, { plugin: "@b/cursor", window: "island" }), { code: "forbidden" });
  await assert.rejects(
    () => host.impl.setRegions({ regions: [{ id: "bad", x: 0, y: 0, width: 0, height: 10 }] }, { plugin: "@a/hover" }),
    { code: "bad-params" },
  );

  const setRes = await host.impl.setRegions(
    { regions: [{ id: "edge", x: 0, y: 100, width: 16, height: 240, enterDelayMs: 60 }] },
    { plugin: "@a/hover" },
  );
  assert.deepEqual(setRes, { count: 1 });

  const subRes = await host.impl.subscribe({ throttleMs: 50 }, { plugin: "@b/cursor" });
  assert.deepEqual(subRes, { active: true, throttleMs: 50 });

  host.emitRust("pointerMonitor.event", {
    pluginId: "@a/hover",
    kind: "regionEnter",
    data: { regionId: "edge", x: 4, y: 140, at: 1000 },
  });
  host.emitRust("pointerMonitor.event", {
    pluginId: "@b/cursor",
    kind: "move",
    data: { x: 420, y: 310, at: 1050 },
  });

  assert.equal(host.emitted.length, 2);
  assert.deepEqual(host.emitted[0], {
    event: "regionEnter",
    data: { regionId: "edge", x: 4, y: 140, at: 1000 },
    targetPlugin: "@a/hover",
  });
  assert.deepEqual(host.emitted[1], {
    event: "move",
    data: { x: 420, y: 310, at: 1050 },
    targetPlugin: "@b/cursor",
  });

  entries[0].fork = null;
  entries[0].options.disabled = true;
  host.triggerStatus();
  assert.ok(host.calls.some((call) => call.method === "pointerMonitor.releasePlugin" && call.params.pluginId === "@a/hover"));

  host.dispose();
  assert.ok(host.calls.some((call) => call.method === "pointerMonitor.releasePlugin" && call.params.pluginId === "@b/cursor"));
});
