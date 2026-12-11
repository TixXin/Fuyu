import assert from "node:assert/strict";
import { test } from "node:test";
import { fromComputerControlRust, provideComputerControlService } from "../../../src/desktop/ui/features/device-events/host/computerControlHost.mjs";

const SOURCE = Symbol.for("fuyu.plugin-source");
const TIER = Symbol.for("fuyu.plugin-tier");

function createFakeHost(entries, rustHandlers = {}) {
  const calls = [];
  let providedImpl = null;
  const ctx = {
    loader: { entries: () => entries },
    rust: {
      call: async (method, params) => {
        calls.push({ method, params });
        if (rustHandlers[method]) return rustHandlers[method](params);
        return null;
      },
    },
    services: {
      provide: (_def, impl) => {
        providedImpl = impl;
        return {};
      },
    },
  };
  provideComputerControlService(ctx);
  return { impl: providedImpl, calls };
}

function makeEntry(id, { source = "market", permissions = [], tier = "main" } = {}) {
  return {
    fork: {},
    options: {
      id,
      [SOURCE]: { source, declared: { permissions } },
      ...(tier === "restricted" ? { [TIER]: "restricted" } : {}),
    },
  };
}

const entries = () => [
  makeEntry("@a/none"),
  makeEntry("@a/reader", { permissions: ["computer:read"] }),
  makeEntry("@a/driver", { permissions: ["computer:read", "computer:control"] }),
  makeEntry("@a/hand", { permissions: ["computer:read", "computer:control"], tier: "restricted" }),
];

test("computer-control/v1 reads need computer:read and restricted plugins are refused outright", async () => {
  const host = createFakeHost(entries(), { "computerControl.listWindows": () => ({ windows: [] }) });
  assert.throws(() => host.impl.listWindows(null, { plugin: "@a/none" }), { code: "permission-undeclared" });
  assert.deepEqual(await host.impl.listWindows(null, { plugin: "@a/reader" }), { windows: [] });
  assert.throws(() => host.impl.listWindows(null, { plugin: "@a/hand" }), { code: "forbidden" });
  assert.throws(() => host.impl.snapshot({ windowId: 3 }, { plugin: "@a/driver", window: "peer" }), { code: "forbidden" });
  assert.throws(() => host.impl.act({ generationId: "g1", windowId: 3, ref: "@e1", action: "press" }, { plugin: "@a/hand", window: "peer" }), { code: "forbidden" });
  assert.deepEqual(host.calls.map((call) => call.method), ["computerControl.listWindows"]);
});

test("computer-control/v1 act needs computer:control, the host part, and well-formed params", async () => {
  const host = createFakeHost(entries(), { "computerControl.act": () => ({ ok: true, mode: "background" }) });
  const act = { generationId: "g1", windowId: 3, ref: "@e2", action: "setValue", value: "hi" };
  assert.throws(() => host.impl.act(act, { plugin: "@a/reader" }), { code: "permission-undeclared" });
  assert.throws(() => host.impl.act(act, { plugin: "@a/driver", window: "plugin-window-1" }), { code: "forbidden" });
  assert.throws(() => host.impl.act({ ...act, action: "drag" }, { plugin: "@a/driver" }), { code: "bad-params" });
  assert.throws(() => host.impl.act({ ...act, windowId: -1 }, { plugin: "@a/driver" }), { code: "bad-params" });
  assert.throws(() => host.impl.act({ ...act, ref: "" }, { plugin: "@a/driver" }), { code: "bad-params" });
  assert.deepEqual(await host.impl.act(act, { plugin: "@a/driver" }), { ok: true, mode: "background" });
  assert.deepEqual(host.calls.at(-1), {
    method: "computerControl.act",
    params: { pluginId: "@a/driver", restricted: false, generationId: "g1", windowId: 3, reference: "@e2", action: "setValue", value: "hi" },
  });
});

test("computer-control/v1 snapshot and capture validate limits and name the caller", async () => {
  const host = createFakeHost(entries(), {
    "computerControl.snapshot": () => ({ generationId: "g1", nodes: [] }),
    "computerControl.captureWindow": () => ({ mime: "image/jpeg" }),
  });
  assert.throws(() => host.impl.snapshot({ windowId: 3, maxDepth: 99 }, { plugin: "@a/reader" }), { code: "bad-params" });
  assert.throws(() => host.impl.snapshot({ windowId: 3, interactiveOnly: "yes" }, { plugin: "@a/reader" }), { code: "bad-params" });
  await host.impl.snapshot({ windowId: 3, maxDepth: 8 }, { plugin: "@a/reader" });
  assert.deepEqual(host.calls.at(-1).params, { pluginId: "@a/reader", windowId: 3, maxDepth: 8, interactiveOnly: null });
  await host.impl.snapshot({ windowId: 3 }, { window: "island" });
  assert.equal(host.calls.at(-1).params.pluginId, "fuyu.app");
  assert.throws(() => host.impl.captureWindow({ windowId: 3, quality: 100 }, { plugin: "@a/reader" }), { code: "bad-params" });
  await host.impl.captureWindow({ windowId: 3, maxWidth: 800 }, { plugin: "@a/reader" });
  assert.deepEqual(host.calls.at(-1).params, { windowId: 3, maxWidth: 800, quality: null });
});

test("computer-control/v1 reports the control grant only to declared, trusted plugins", async () => {
  const host = createFakeHost(entries(), { "systemControl.grantStatus": () => ({ computer: true }) });
  assert.deepEqual(await host.impl.permissions(null, { plugin: "@a/driver" }), { readDeclared: true, controlDeclared: true, controlGranted: true });
  assert.deepEqual(await host.impl.permissions(null, { plugin: "@a/reader" }), { readDeclared: true, controlDeclared: false, controlGranted: false });
  assert.deepEqual(await host.impl.permissions(null, { plugin: "@a/hand", window: "peer" }), { readDeclared: false, controlDeclared: true, controlGranted: false });
});

test("computer-control/v1 stop is global only for Fuyu's windows and plugins that declare computer:control", async () => {
  const host = createFakeHost(entries(), { "computerControl.stop": () => ({ stopped: true, until: 1 }) });
  await host.impl.stop(null, { plugin: "@a/reader" });
  assert.deepEqual(host.calls.at(-1).params, { pluginId: "@a/reader", global: false });
  await host.impl.stop(null, { plugin: "@a/driver" });
  assert.deepEqual(host.calls.at(-1).params, { pluginId: "@a/driver", global: true });
  await host.impl.stop(null, { window: "island" });
  assert.deepEqual(host.calls.at(-1).params, { pluginId: null, global: true });
  assert.throws(() => host.impl.stop(null, { plugin: "@a/none" }), { code: "permission-undeclared" });
});

test("computer-control/v1 passes Rust guard codes through unchanged", () => {
  for (const code of ["STALE_REF", "SCREEN_LOCKED", "RESTRICTED_APP", "NO_PERMISSION", "RATE_LIMITED", "WINDOW_GONE"]) {
    assert.equal(fromComputerControlRust({ code, message: "x" }).code, code);
  }
  assert.equal(fromComputerControlRust({ code: "weird" }).code, "FAILED");
  assert.equal(fromComputerControlRust({ code: "inactive" }).code, "not-ready");
});
