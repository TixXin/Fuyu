import assert from "node:assert/strict";
import { test } from "node:test";
import { provideSystemControlService } from "../../../src/desktop/ui/features/plugin-kernel/host/systemControlHost.mjs";

const SOURCE = Symbol.for("fuyu.plugin-source");
const TIER = Symbol.for("fuyu.plugin-tier");

function createFakeHost(entries, rustHandlers = {}) {
  const calls = [];
  const emitted = [];
  const rustListeners = new Map();
  const statusListeners = [];
  let providedImpl = null;
  let interestHandler = null;
  const cleanups = [];

  const ctx = {
    root: {},
    loader: {
      entries: () => entries,
    },
    on: (event, fn) => {
      if (event === "internal/status") statusListeners.push(fn);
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
          onInterest: (fn) => {
            interestHandler = fn;
          },
          emit: (event, data) => {
            emitted.push({ event, data });
          },
        };
      },
    },
  };

  provideSystemControlService(ctx);
  return {
    impl: providedImpl,
    calls,
    emitted,
    triggerInterest: (events) => interestHandler?.(events),
    triggerRustEvent: (event, payload) => rustListeners.get(event)?.(payload),
    triggerStatus: () => statusListeners.forEach((fn) => fn()),
    dispose: () => cleanups.forEach((fn) => fn()),
  };
}

function makeEntry(id, { source = "market", permissions = [], tier = "main", active = true } = {}) {
  return {
    fork: active ? {} : null,
    options: {
      id,
      disabled: !active,
      [SOURCE]: { source, declared: { permissions } },
      ...(tier === "restricted" ? { [TIER]: "restricted" } : {}),
    },
  };
}

test("system-control/v1 requires system:read for reads and allows restricted plugins to read when declared", async () => {
  const host = createFakeHost(
    [
      makeEntry("@a/none", { permissions: [] }),
      makeEntry("@a/reader", { permissions: ["system:read"] }),
      makeEntry("@a/hand", { permissions: ["system:read", "system:audio"], tier: "restricted" }),
    ],
    {
      "systemControl.levels": () => ({ volume: 0.5, muted: false, brightness: 0.8, brightnessSettable: true }),
    },
  );

  assert.throws(() => host.impl.levels(null, { plugin: "@a/none" }), { code: "permission-undeclared" });
  const levels = await host.impl.levels(null, { plugin: "@a/reader" });
  assert.equal(levels.volume, 0.5);

  const restrictedLevels = await host.impl.levels(null, { plugin: "@a/hand", window: "peer" });
  assert.equal(restrictedLevels.volume, 0.5);

  assert.throws(() => host.impl.setVolume({ level: 0.3 }, { plugin: "@a/hand", window: "peer" }), { code: "forbidden" });
});

test("system-control/v1 blocks writes from hand-installed plugins in single-process mode without a restricted tier tag", async () => {
  const host = createFakeHost(
    [
      makeEntry("@a/hand-all", {
        source: "manual",
        permissions: ["system:read", "system:audio", "system:display", "system:power", "system:apps", "system:radio"],
        tier: "all",
      }),
    ],
    {
      "systemControl.levels": () => ({ volume: 0.4, muted: false, brightness: 0.7, brightnessSettable: true }),
      "systemControl.grantStatus": () => ({ audio: true, display: true, power: true, apps: true, radio: true }),
    },
  );
  assert.equal((await host.impl.levels(null, { plugin: "@a/hand-all" })).volume, 0.4);
  const perm = await host.impl.permissions(null, { plugin: "@a/hand-all" });
  assert.deepEqual(perm.granted, { audio: false, display: false, power: false, apps: false, radio: false });
  assert.throws(() => host.impl.setVolume({ level: 0.3 }, { plugin: "@a/hand-all" }), { code: "forbidden" });
  assert.throws(() => host.impl.setBrightness({ level: 0.5 }, { plugin: "@a/hand-all" }), { code: "forbidden" });
  await assert.rejects(host.impl.setKeepAwake({ active: true }, { plugin: "@a/hand-all" }), { code: "forbidden" });
  assert.throws(() => host.impl.launchApp({ target: "calculator" }, { plugin: "@a/hand-all" }), { code: "forbidden" });
  assert.throws(() => host.impl.power({ action: "displayOff" }, { plugin: "@a/hand-all" }), { code: "forbidden" });
  assert.throws(() => host.impl.setRadio({ wifi: true }, { plugin: "@a/hand-all" }), { code: "forbidden" });
  assert.throws(() => host.impl.trimMemoryApps(null, { plugin: "@a/hand-all" }), { code: "forbidden" });
});

test("system-control/v1 blocks window writes, enforces declared scopes and validates parameters", async () => {
  const host = createFakeHost(
    [
      makeEntry("@a/panel", { permissions: ["system:read", "system:audio", "system:apps"] }),
    ],
    {
      "systemControl.setVolume": ({ level }) => ({ volume: level, muted: false, brightness: null, brightnessSettable: false }),
      "systemControl.launchApp": () => ({ launched: true }),
    },
  );

  assert.throws(() => host.impl.setVolume({ level: 0.5 }, { plugin: "@a/panel", window: "desktop-widgets" }), { code: "forbidden" });
  assert.throws(() => host.impl.setBrightness({ level: 0.5 }, { plugin: "@a/panel" }), { code: "permission-undeclared" });
  assert.throws(() => host.impl.setVolume({ level: 2 }, { plugin: "@a/panel" }), { code: "bad-params" });
  assert.throws(() => host.impl.launchApp({ target: "calc", path: "/Applications/Calc.app" }, { plugin: "@a/panel" }), { code: "bad-params" });

  const updated = await host.impl.setVolume({ level: 0.7 }, { plugin: "@a/panel" });
  assert.equal(updated.volume, 0.7);
  const launched = await host.impl.launchApp({ target: "calculator" }, { plugin: "@a/panel" });
  assert.equal(launched.launched, true);
});

test("system-control/v1 merges permissions, watches on demand and releases keep-awake when a plugin stops", async () => {
  const powerEntry = makeEntry("@a/awake", { permissions: ["system:read", "system:power"] });
  const host = createFakeHost([powerEntry], {
    "systemControl.grantStatus": () => ({ audio: true, display: false, power: true, apps: false }),
    "systemControl.setKeepAwake": ({ active }) => ({
      active,
      agentActive: false,
      manualActive: false,
      keepDisplay: false,
      manualExpiresAt: null,
      pluginHolders: active ? 1 : 0,
      heldByPlugin: active,
    }),
  });

  const perm = await host.impl.permissions(null, { plugin: "@a/awake" });
  assert.equal(perm.readDeclared, true);
  assert.equal(perm.granted.audio, false);
  assert.equal(perm.granted.power, true);

  await host.impl.setKeepAwake({ active: true }, { plugin: "@a/awake" });
  powerEntry.fork = null;
  powerEntry.options.disabled = true;
  host.triggerStatus();
  assert.ok(host.calls.some((call) => call.method === "systemControl.releasePlugin" && call.params.pluginId === "@a/awake"));

  host.triggerInterest(["changed"]);
  assert.ok(host.calls.some((call) => call.method === "systemControl.watch" && call.params.watching === true));
  host.triggerRustEvent("systemControl.changed", { kind: "levels", at: 1234 });
  assert.deepEqual(host.emitted, [{ event: "changed", data: { kind: "levels", at: 1234 } }]);

  host.dispose();
  assert.ok(host.calls.some((call) => call.method === "systemControl.watch" && call.params.watching === false));
});

test("system-control/v1 power and setRadio need their own write scopes, check params and reach Rust with the caller", async () => {
  const host = createFakeHost(
    [
      makeEntry("@a/power", { permissions: ["system:read", "system:power"] }),
      makeEntry("@a/radio", { permissions: ["system:read", "system:radio"] }),
      makeEntry("@a/hand", { permissions: ["system:read", "system:radio"], tier: "restricted" }),
    ],
    {
      "systemControl.grantStatus": () => ({ audio: false, display: false, power: false, apps: false, computer: false, radio: true, input: false }),
      "systemControl.setRadio": () => ({ bluetooth: false, wifi: true }),
    },
  );
  await assert.rejects(Promise.resolve().then(() => host.impl.power({ action: "lock" }, { plugin: "@a/radio" })), { code: "permission-undeclared" });
  await assert.rejects(Promise.resolve().then(() => host.impl.power({ action: "shutdown" }, { plugin: "@a/power" })), { code: "bad-params" });
  await host.impl.power({ action: "displayOff" }, { plugin: "@a/power" });
  await assert.rejects(Promise.resolve().then(() => host.impl.setRadio({ wifi: true }, { plugin: "@a/power" })), { code: "permission-undeclared" });
  await assert.rejects(Promise.resolve().then(() => host.impl.setRadio({}, { plugin: "@a/radio" })), { code: "bad-params" });
  await assert.rejects(Promise.resolve().then(() => host.impl.setRadio({ wifi: "on" }, { plugin: "@a/radio" })), { code: "bad-params" });
  await assert.rejects(Promise.resolve().then(() => host.impl.setRadio({ wifi: true }, { plugin: "@a/hand" })), { code: "forbidden" });
  await assert.rejects(Promise.resolve().then(() => host.impl.setRadio({ wifi: true }, { plugin: "@a/radio", window: "island" })), { code: "forbidden" });
  assert.deepEqual(await host.impl.setRadio({ bluetooth: false }, { plugin: "@a/radio" }), { bluetooth: false, wifi: true });
  assert.deepEqual(
    host.calls.filter((call) => call.method === "systemControl.power" || call.method === "systemControl.setRadio"),
    [
      { method: "systemControl.power", params: { pluginId: "@a/power", action: "displayOff" } },
      { method: "systemControl.setRadio", params: { pluginId: "@a/radio", bluetooth: false, wifi: null } },
    ],
  );
  const perm = await host.impl.permissions(null, { plugin: "@a/radio" });
  assert.equal(perm.declared.radio, true);
  assert.equal(perm.granted.radio, true);
  await assert.rejects(Promise.resolve().then(() => host.impl.displays(null, { plugin: "@a/none" })), { code: "permission-undeclared" });
});
