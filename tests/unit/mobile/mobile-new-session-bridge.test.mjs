import assert from "node:assert/strict";
import { test } from "node:test";
import { createHandlers, TranscriptFanout } from "../../../plugins/v3/official/mobile-bridge/src/handlers.ts";
import { DEFAULT_CONFIG } from "../../../plugins/v3/official/mobile-bridge/src/model.ts";
import { unpairHandlers } from "../../../plugins/v3/official/mobile-bridge/src/unpairHandler.ts";
import { forgetNewSessionDevice } from "../../../plugins/v3/official/mobile-bridge/src/newSession.ts";

function fakeContext(deviceId = "dev-1", devices = [{ id: "dev-1", name: "Renamed", pairedName: "Original iPhone" }]) {
  return {
    deviceId,
    session: { link: { kind: "lan" }, closing: false },
    gateway: {
      listDevices: () => devices,
      revokeSelf: () => true,
    },
    afterReply: (fn) => void fn(),
  };
}

function makeHandlers(controlOverrides = {}, approvalsOverrides = {}) {
  const calls = [];
  const control = {
    capabilities: async () => ({ canSendPrompt: true }),
    sendPrompt: async () => ({ accepted: true }),
    interrupt: async () => ({ stopped: true }),
    listAdapters: async () => ({ adapters: [] }),
    newSessionOptions: async (params) => {
      calls.push({ method: "newSessionOptions", params });
      return {
        allowed: true,
        dirs: [{ id: "dir-1", label: "repo", path: "~/repo" }],
        agents: [{ provider: "claudeCode", permissionModes: ["default", "plan", "acceptEdits"], effortOptions: ["low", "medium", "high", "max"] }],
        limits: { minIntervalMs: 30_000, perTenMinutes: 3, perDay: 20, maxRunning: 2 },
      };
    },
    startSession: async (params) => {
      calls.push({ method: "startSession", params });
      return { accepted: true, provider: "claudeCode", sessionId: "12345678-1234-4123-8123-123456789abc", pending: true };
    },
    forgetDevice: async (params) => {
      calls.push({ method: "forgetDevice", params });
      return { removed: true };
    },
    newSessionLog: async (params) => {
      calls.push({ method: "newSessionLog", params });
      return { entries: [] };
    },
    ...controlOverrides,
  };
  const approvals = {
    list: async () => ({ approvals: [] }),
    decide: async () => ({ accepted: true }),
    permission: async () => ({ readDeclared: true, decideDeclared: true, decideGrant: "allow-and-deny" }),
    on: () => () => undefined,
    ...approvalsOverrides,
  };
  const services = {
    agents: { sessions: async () => ({ sessions: [], others: [] }), on: () => () => undefined },
    transcript: { tail: async () => ({}), subscribe: async () => ({}), unsubscribe: async () => ({}), toolOutput: async () => ({}), on: () => () => undefined },
    control,
    approvals,
    todos: { list: async () => ({}), add: async () => ({}), update: async () => ({}), remove: async () => ({}), on: () => () => undefined },
    context: null,
    system: null,
    appearance: { get: async () => ({}), on: () => () => undefined },
  };
  const handlers = createHandlers(services, new TranscriptFanout(services), () => DEFAULT_CONFIG, () => "My Mac");
  return { handlers, calls, control };
}

test("agents.newSession rejects extra fields like path/cwd, missing clientId and invalid permissionMode", async () => {
  const { handlers, calls } = makeHandlers();
  const base = { dirId: "dir-1", provider: "claudeCode", text: "hello", clientId: "cid-1" };

  await assert.rejects(() => handlers["agents.newSession"]({ ...base, path: "/etc" }, fakeContext()), { code: "BAD_PARAMS" });
  await assert.rejects(() => handlers["agents.newSession"]({ ...base, cwd: "/tmp" }, fakeContext()), { code: "BAD_PARAMS" });
  await assert.rejects(() => handlers["agents.newSession"]({ ...base, extra: 1 }, fakeContext()), { code: "BAD_PARAMS" });
  await assert.rejects(() => handlers["agents.newSession"]({ dirId: "dir-1", provider: "claudeCode", text: "hello" }, fakeContext()), { code: "BAD_PARAMS" });
  await assert.rejects(() => handlers["agents.newSession"]({ ...base, text: "   " }, fakeContext()), { code: "BAD_PARAMS" });
  await assert.rejects(() => handlers["agents.newSession"]({ ...base, permissionMode: "bypassPermissions" }, fakeContext()), { code: "BAD_PARAMS" });
  assert.deepEqual(calls, []);
});

test("agents.newSessionOptions hides lists when disallowed and strips acceptEdits when phone cannot approve", async () => {
  const denied = makeHandlers({
    newSessionOptions: async () => ({ allowed: false, dirs: [{ id: "leak", label: "leak", path: "~/leak" }], agents: [] }),
  });
  assert.deepEqual(await denied.handlers["agents.newSessionOptions"]({}, fakeContext()), { allowed: false });

  const denyOnly = makeHandlers({}, {
    permission: async () => ({ readDeclared: true, decideDeclared: true, decideGrant: "deny-only" }),
  });
  const opts = await denyOnly.handlers["agents.newSessionOptions"]({}, fakeContext());
  assert.equal(opts.allowed, true);
  assert.deepEqual(opts.agents[0].permissionModes, ["default", "plan"]);

  await assert.rejects(
    () => denyOnly.handlers["agents.newSession"]({ dirId: "dir-1", provider: "claudeCode", text: "hi", permissionMode: "acceptEdits", clientId: "cid-2" }, fakeContext()),
    { code: "PERMISSION_DENIED" },
  );
  assert.equal(denyOnly.calls.filter((call) => call.method === "startSession").length, 0);
});

test("agents.newSession uses pairedName from device book and gracefully handles old desktop without startSession", async () => {
  const { handlers, calls } = makeHandlers();
  const res = await handlers["agents.newSession"](
    { dirId: "dir-1", provider: "claudeCode", text: "hi", permissionMode: "default", clientId: "cid-3" },
    fakeContext("dev-1", [{ id: "dev-1", name: "SpoofedName", pairedName: "Confirmed iPhone" }]),
  );
  assert.equal(res.accepted, true);
  assert.equal(calls[0].params.pairedName, "Confirmed iPhone");
  assert.equal(calls[0].params.deviceId, "dev-1");

  const oldDesktop = makeHandlers({ newSessionOptions: undefined, startSession: undefined, newSessionLog: undefined });
  assert.deepEqual(await oldDesktop.handlers["agents.newSessionOptions"]({}, fakeContext()), { allowed: false });
  const oldStart = await oldDesktop.handlers["agents.newSession"]({ dirId: "dir-1", provider: "claudeCode", text: "hi", clientId: "cid-4" }, fakeContext());
  assert.equal(oldStart.accepted, false);
  assert.equal(oldStart.errorCode, "DESKTOP_TOO_OLD");
});

test("unpair and forgetNewSessionDevice notify control.forgetDevice", async () => {
  const { calls, control } = makeHandlers();
  const unpair = unpairHandlers({ forget: () => undefined }, () => undefined, (id) => forgetNewSessionDevice(control, id));
  await unpair["device.unpair"]({}, fakeContext("dev-9"));
  assert.deepEqual(calls, [{ method: "forgetDevice", params: { deviceId: "dev-9" } }]);
});
