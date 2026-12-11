import assert from "node:assert/strict";
import { test } from "node:test";
import { fromNotificationsRust, provideNotificationsService, showParams } from "../../../src/desktop/ui/features/device-events/host/notificationsHost.mjs";

const SOURCE = Symbol.for("fuyu.plugin-source");
const TIER = Symbol.for("fuyu.plugin-tier");

function entry(id, { permissions = [], tier = "main" } = {}) {
  return { options: { id, [SOURCE]: { source: "market", declared: { permissions } }, ...(tier === "restricted" ? { [TIER]: "restricted" } : {}) } };
}

function fakeHost(rust = {}) {
  const calls = [];
  const emitted = [];
  const listeners = new Map();
  let impl = null;
  const ctx = {
    loader: { entries: () => [entry("@a/none"), entry("@a/poster", { permissions: ["notifications:show"] }), entry("@a/hand", { permissions: ["notifications:show"], tier: "restricted" })] },
    rust: {
      call: async (method, params) => {
        calls.push({ method, params });
        return rust[method] ? rust[method](params) : null;
      },
      on: (event, listener) => listeners.set(event, listener),
    },
    services: {
      provide: (_definition, provided) => {
        impl = provided;
        return { emitOwn: (event, data, plugin) => emitted.push({ event, data, plugin }) };
      },
    },
  };
  provideNotificationsService(ctx);
  return { impl, calls, emitted, listeners };
}

test("notifications/v1 show needs notifications:show, the host part and a market or trusted plugin before it reaches Rust", async () => {
  const { impl, calls } = fakeHost({ "notifications.show": (params) => ({ id: params.id, shown: true }) });
  assert.throws(() => impl.show({ title: "Hi" }, { plugin: "@a/none" }), { code: "permission-undeclared" });
  assert.throws(() => impl.show({ title: "Hi" }, { plugin: "@a/hand" }), { code: "forbidden" });
  assert.throws(() => impl.show({ title: "Hi" }, { plugin: "@a/poster", window: "island" }), { code: "forbidden" });
  assert.throws(() => impl.show({ title: "Hi" }, {}), { code: "forbidden" });
  assert.equal(calls.length, 0);
  assert.deepEqual(await impl.show({ id: "done", title: "Build", body: "Passed", actions: [{ id: "open", title: "Open" }] }, { plugin: "@a/poster" }), { id: "done", shown: true });
  assert.deepEqual(calls, [{ method: "notifications.show", params: { pluginId: "@a/poster", id: "done", title: "Build", body: "Passed", actions: [{ id: "open", title: "Open" }], silent: false } }]);
});

test("notifications/v1 show checks its fields: at most three buttons, unique ids, sane lengths, an id when none is given", () => {
  const nextId = () => "n-1";
  assert.deepEqual(showParams({ title: "T" }, nextId), { id: "n-1", title: "T", body: "", actions: [], silent: false });
  const four = [1, 2, 3, 4].map((n) => ({ id: `a${n}`, title: "x" }));
  for (const bad of [
    null,
    { title: "" },
    { title: "x".repeat(201) },
    { title: "T", body: 3 },
    { title: "T", actions: four },
    { title: "T", actions: [{ id: "a", title: "x" }, { id: "a", title: "y" }] },
    { title: "T", actions: [{ id: "bad id", title: "x" }] },
    { title: "T", actions: [{ id: "a", title: "x".repeat(41) }] },
    { title: "T", id: "has space" },
    { title: "T", silent: "yes" },
  ]) {
    assert.throws(() => showParams(bad, nextId), { code: "bad-params" }, JSON.stringify(bad));
  }
});

test("a click on a notification or one of its buttons reaches only the plugin that showed it", () => {
  const { listeners, emitted } = fakeHost();
  const deliver = listeners.get("notifications.action");
  deliver({ pluginId: "@a/poster", id: "done", action: "open", at: 5 });
  deliver({ pluginId: "@a/poster", id: "done", action: null, at: 6 });
  deliver({ id: "done" });
  assert.deepEqual(emitted, [
    { event: "action", data: { id: "done", action: "open", at: 5 }, plugin: "@a/poster" },
    { event: "action", data: { id: "done", action: null, at: 6 }, plugin: "@a/poster" },
  ]);
});

test("permissions reports the user's switch and the system's state, and Rust errors keep their code", async () => {
  const { impl } = fakeHost({ "notifications.permissions": () => ({ granted: false, osReady: true }) });
  assert.deepEqual(await impl.permissions(null, { plugin: "@a/poster" }), { declared: true, granted: false, osReady: true });
  assert.deepEqual(await impl.permissions(null, { plugin: "@a/none" }), { declared: false, granted: false, osReady: false });
  assert.equal(fromNotificationsRust({ code: "permission-denied", message: "off" }).code, "permission-denied");
  assert.equal(fromNotificationsRust({ code: "weird", message: "x" }).code, "failed");
});
