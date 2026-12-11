import assert from "node:assert/strict";
import { test } from "node:test";
import { provideSelectionService } from "../../../src/desktop/ui/features/device-events/host/selectionHost.mjs";

const SOURCE = Symbol.for("fuyu.plugin-source");
const TIER = Symbol.for("fuyu.plugin-tier");

function createHost(entries, rustHandlers = {}) {
  const calls = [];
  let impl = null;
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
      provide: (_def, provided) => {
        impl = provided;
        return {};
      },
    },
  };
  provideSelectionService(ctx);
  return { impl, calls };
}

function entry(id, { permissions = ["selection:read"], tier = "main", source = "market" } = {}) {
  return {
    fork: {},
    options: { id, [SOURCE]: { source, declared: { permissions } }, ...(tier === "restricted" ? { [TIER]: "restricted" } : {}) },
  };
}

const denied = () => {
  throw Object.assign(new Error("User has not allowed this plugin to read the selected text."), { code: "permission-denied" });
};

test("selection/v1 get passes the Rust refusal through when the user has not granted it", async () => {
  const host = createHost([entry("@alice/ask")], { "selection.get": denied });
  await assert.rejects(host.impl.get({}, { plugin: "@alice/ask" }), { code: "permission-denied" });
  assert.deepEqual(host.calls, [{ method: "selection.get", params: { pluginId: "@alice/ask", fallback: true } }]);
});

test("selection/v1 refuses a hand-installed plugin before reaching Rust", async () => {
  const host = createHost([entry("@alice/ask", { tier: "restricted" })]);
  await assert.rejects(host.impl.get({}, { plugin: "@alice/ask" }), { code: "forbidden" });
  await assert.rejects(host.impl.get({}, { plugin: "@bob/ask", window: "peer" }), { code: "forbidden" });
  assert.deepEqual(await host.impl.permissions({}, { plugin: "@alice/ask" }), { declared: true, granted: false, osReady: true });
  assert.deepEqual(host.calls, []);
});

test("selection/v1 refuses windows and plugins that did not declare selection:read", async () => {
  const host = createHost([entry("@alice/ask"), entry("@bob/quiet", { permissions: [] })]);
  await assert.rejects(host.impl.get({}, { plugin: "@alice/ask", window: "panel" }), { code: "forbidden" });
  await assert.rejects(host.impl.get({}, { plugin: "@bob/quiet" }), { code: "permission-undeclared" });
  await assert.rejects(host.impl.get({ fallback: "yes" }, { plugin: "@alice/ask" }), { code: "bad-params" });
  assert.deepEqual(host.calls, []);
});

test("selection/v1 get forwards fallback: false and returns what Rust read", async () => {
  const read = { text: "hello", truncated: false, source: "accessibility", app: "Notes", at: 5 };
  const host = createHost([entry("@alice/ask")], {
    "selection.get": () => read,
    "selection.grantStatus": () => ({ granted: true, osReady: false }),
  });
  assert.deepEqual(await host.impl.get({ fallback: false }, { plugin: "@alice/ask" }), read);
  assert.deepEqual(host.calls[0].params, { pluginId: "@alice/ask", fallback: false });
  assert.deepEqual(await host.impl.permissions(undefined, { plugin: "@alice/ask" }), { declared: true, granted: true, osReady: false });
});
