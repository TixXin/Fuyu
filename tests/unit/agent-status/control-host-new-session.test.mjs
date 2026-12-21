import assert from "node:assert/strict";
import { test } from "node:test";
import { provideControlService } from "../../../src/desktop/ui/features/agent-status/host/controlHost.mjs";

const SOURCE = Symbol.for("fuyu.plugin-source");
const TIER = Symbol.for("fuyu.plugin-tier");
const BRIDGE = { plugin: "@fuyu/mobile-bridge" };

function plugin(id, source, { permissions = [], restricted = false, official = false } = {}) {
  return { options: { id, [SOURCE]: { source, official, declared: { permissions } }, ...(restricted ? { [TIER]: "restricted" } : {}) } };
}

const PLUGINS = [
  plugin("@fuyu/mobile-bridge", "market", { official: true }),
  plugin("granted-tool", "market", { permissions: ["computer:control"] }),
  plugin("hand-installed-bridge", "manual", { permissions: ["computer:control"], restricted: true }),
  plugin("agents", "builtin"),
];

const NON_BRIDGE_CALLERS = [
  { plugin: "granted-tool" },
  { plugin: "agents" },
  { plugin: "hand-installed-bridge" },
  { plugin: "not-loaded" },
  { plugin: "@fuyu/mobile-bridge", window: "settings" },
  { window: "island" },
  undefined,
];

function harness(extraPlugins = PLUGINS) {
  const rustCalls = [];
  let impl = null;
  const ctx = {
    loader: { entries: () => [...extraPlugins] },
    extensions: { define: () => ({ list: () => [], invoke: async () => null, onChange: () => () => undefined, dispose: async () => undefined }) },
    rust: {
      call: async (method, params) => {
        rustCalls.push({ method, params });
        if (method === "agents.control.newSessionOptions") {
          return { allowed: true, dirs: [{ id: "dir-1", label: "repo", path: "~/repo" }], agents: [{ provider: "claudeCode", permissionModes: ["default", "plan"] }] };
        }
        if (method === "agents.control.startSession") {
          return { accepted: true, provider: "claudeCode", sessionId: "12345678-1234-4123-8123-123456789abc", pending: true, dirLabel: "repo" };
        }
        if (method === "agents.control.forgetMobileDevice") return { removed: true };
        if (method === "agents.control.newSessionLog") return { entries: [] };
        if (method === "systemControl.grantStatus") return { computer: true };
        throw new Error(`unexpected rust method ${method}`);
      },
    },
    services: { provide: (_def, provided) => ((impl = provided), { emit: () => undefined }) },
    effect: () => undefined,
  };
  provideControlService(ctx);
  return { impl, rustCalls };
}

const VALID_START = {
  deviceId: "dev-1",
  pairedName: "My iPhone",
  dirId: "dir-1",
  provider: "claudeCode",
  text: "hello",
  permissionMode: "default",
  clientId: "cid-1",
};

test("startSession, newSessionOptions, forgetDevice and newSessionLog refuse every caller except the mobile bridge host", async () => {
  for (const caller of NON_BRIDGE_CALLERS) {
    const h = harness();
    const label = JSON.stringify(caller);
    const start = await h.impl.startSession(VALID_START, caller);
    assert.equal(start.accepted, false, label);
    assert.equal(start.errorCode, "DESKTOP_CONTROL_NOT_GRANTED", label);

    const opts = await h.impl.newSessionOptions({ deviceId: "dev-1" }, caller);
    assert.deepEqual(opts, { allowed: false }, label);

    await assert.rejects(() => h.impl.forgetDevice({ deviceId: "dev-1" }, caller), { code: "forbidden" }, label);
    await assert.rejects(() => h.impl.newSessionLog({ deviceId: "dev-1" }, caller), { code: "forbidden" }, label);
    assert.deepEqual(h.rustCalls, [], label);
  }
});

test("restricted or manually sourced mobile-bridge is also refused", async () => {
  const h = harness([plugin("@fuyu/mobile-bridge", "manual", { restricted: true })]);
  const start = await h.impl.startSession(VALID_START, BRIDGE);
  assert.equal(start.accepted, false);
  assert.equal(start.errorCode, "DESKTOP_CONTROL_NOT_GRANTED");
  assert.deepEqual(h.rustCalls, []);
});

test("mobile-bridge host calls forward cleanly and reject extra fields like path or cwd", async () => {
  const h = harness();
  await assert.rejects(() => h.impl.startSession({ ...VALID_START, path: "/etc" }, BRIDGE), { code: "bad-params" });
  await assert.rejects(() => h.impl.startSession({ ...VALID_START, cwd: "/tmp" }, BRIDGE), { code: "bad-params" });
  await assert.rejects(() => h.impl.startSession({ ...VALID_START, permissionMode: "bypassPermissions" }, BRIDGE), { code: "bad-params" });
  assert.deepEqual(h.rustCalls, []);

  const opts = await h.impl.newSessionOptions({ deviceId: "dev-1" }, BRIDGE);
  assert.equal(opts.allowed, true);
  const started = await h.impl.startSession(VALID_START, BRIDGE);
  assert.deepEqual(started, {
    accepted: true,
    provider: "claudeCode",
    sessionId: "12345678-1234-4123-8123-123456789abc",
    pending: true,
  });
  assert.deepEqual(await h.impl.forgetDevice({ deviceId: "dev-1" }, BRIDGE), { removed: true });
  assert.deepEqual(await h.impl.newSessionLog({ deviceId: "dev-1", limit: 10 }, BRIDGE), { entries: [] });
  assert.deepEqual(
    h.rustCalls.map((call) => call.method),
    ["agents.control.newSessionOptions", "agents.control.startSession", "agents.control.forgetMobileDevice", "agents.control.newSessionLog"],
  );
});
