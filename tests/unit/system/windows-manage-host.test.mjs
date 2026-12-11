import assert from "node:assert/strict";
import { test } from "node:test";
import { fromWindowsManageRust, provideWindowsManageService } from "../../../src/desktop/ui/features/device-events/host/windowsManageHost.mjs";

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
  provideWindowsManageService(ctx);
  return { impl: providedImpl, calls };
}

function makeEntry(id, { permissions = [], tier = "main" } = {}) {
  return {
    options: {
      id,
      [SOURCE]: { source: "market", declared: { permissions } },
      ...(tier === "restricted" ? { [TIER]: "restricted" } : {}),
    },
  };
}

const entries = () => [
  makeEntry("@a/none"),
  makeEntry("@a/reader", { permissions: ["windows:read"] }),
  makeEntry("@a/writer", { permissions: ["windows:read", "windows:write"] }),
  makeEntry("@a/hand", { permissions: ["windows:read", "windows:write"], tier: "restricted" }),
];

const LIST = { windows: [], displays: [], at: 1 };

test("windows.manage/v1 list needs windows:read and refuses hand-installed plugins before reaching Rust", async () => {
  const host = createFakeHost(entries(), { "windowsManage.list": () => LIST });
  assert.throws(() => host.impl.list({}, { plugin: "@a/none" }), { code: "permission-undeclared" });
  assert.throws(() => host.impl.list({}, { plugin: "@a/hand" }), { code: "forbidden" });
  assert.throws(() => host.impl.list({}, { plugin: "@a/writer", window: "peer" }), { code: "forbidden" });
  assert.throws(() => host.impl.list({}, { window: "settings" }), { code: "forbidden" });
  assert.throws(() => host.impl.list({ includeMinimized: "yes" }, { plugin: "@a/reader" }), { code: "bad-params" });
  assert.deepEqual(await host.impl.list(undefined, { plugin: "@a/reader" }), LIST);
  assert.deepEqual(host.calls, [{ method: "windowsManage.list", params: { pluginId: "@a/reader", restricted: false, includeMinimized: false } }]);
});

test("windows.manage/v1 writes need windows:write on top of windows:read and only run from the host part", async () => {
  const moved = { id: "42" };
  const host = createFakeHost(entries(), { "windowsManage.snap": () => moved, "windowsManage.move": () => moved });
  const snap = { id: "42", layout: "left-half" };
  assert.throws(() => host.impl.snap(snap, { plugin: "@a/reader" }), { code: "permission-undeclared" });
  assert.throws(() => host.impl.snap(snap, { plugin: "@a/writer", window: "plugin-window-1" }), { code: "forbidden" });
  assert.throws(() => host.impl.snap(snap, { plugin: "@a/hand" }), { code: "forbidden" });
  assert.throws(() => host.impl.snap({ ...snap, layout: "diagonal" }, { plugin: "@a/writer" }), { code: "bad-params" });
  assert.throws(() => host.impl.snap({ ...snap, id: 42 }, { plugin: "@a/writer" }), { code: "bad-params" });
  assert.throws(() => host.impl.snap({ ...snap, display: "" }, { plugin: "@a/writer" }), { code: "bad-params" });
  assert.throws(() => host.impl.move({ id: "42", x: Number.NaN, y: 0 }, { plugin: "@a/writer" }), { code: "bad-params" });
  assert.throws(() => host.impl.resize({ id: "42", width: 0, height: 10 }, { plugin: "@a/writer" }), { code: "bad-params" });
  assert.equal(await host.impl.snap({ ...snap, display: "next" }, { plugin: "@a/writer" }), moved);
  assert.equal(await host.impl.move({ id: "42", x: -1920, y: 40 }, { plugin: "@a/writer" }), moved);
  assert.deepEqual(host.calls, [
    { method: "windowsManage.snap", params: { pluginId: "@a/writer", restricted: false, id: "42", layout: "left-half", display: "next" } },
    { method: "windowsManage.move", params: { pluginId: "@a/writer", restricted: false, id: "42", x: -1920, y: 40 } },
  ]);
});

test("windows.manage/v1 permissions report declared and granted levels separately", async () => {
  const host = createFakeHost(entries(), { "windowsManage.permissions": () => ({ read: true, write: true, osReady: true }) });
  assert.deepEqual(await host.impl.permissions(null, { plugin: "@a/reader" }), {
    declared: { read: true, write: false },
    granted: { read: true, write: false },
    osReady: true,
  });
  assert.deepEqual(await host.impl.permissions(null, { plugin: "@a/writer" }), {
    declared: { read: true, write: true },
    granted: { read: true, write: true },
    osReady: true,
  });
  assert.deepEqual(await host.impl.permissions(null, { plugin: "@a/hand" }), {
    declared: { read: true, write: true },
    granted: { read: false, write: false },
    osReady: false,
  });
  assert.deepEqual(host.calls.map((call) => call.params.pluginId), ["@a/reader", "@a/writer"]);
});

test("windows.manage/v1 keeps Rust's refusal codes and folds unknown ones into failed", () => {
  for (const code of ["permission-denied", "rate-limited", "protected", "not-found", "not-ready"]) {
    assert.equal(fromWindowsManageRust({ code, message: "x" }).code, code);
  }
  assert.equal(fromWindowsManageRust({ code: "inactive", message: "x" }).code, "not-ready");
  assert.equal(fromWindowsManageRust({ code: "boom", message: "x" }).code, "failed");
  assert.equal(fromWindowsManageRust({ code: "boom", message: "x" }).data.reason, "boom");
});
