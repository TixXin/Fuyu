import assert from "node:assert/strict";
import { test } from "node:test";
import { createHello, createIdentity, DesktopGateway, finishHello } from "../../../packages/mobile-client/src/index.mjs";
import { createHandlers, TranscriptFanout } from "../../../plugins/v3/official/mobile-bridge/src/handlers.ts";
import { DEFAULT_CONFIG } from "../../../plugins/v3/official/mobile-bridge/src/model.ts";
import {
  createDeviceIdentityTracker,
  forgetNewSessionDevice,
  NEW_SESSION_READ_MAX_PER_MIN,
  NEW_SESSION_RPC_MAX_PER_MIN,
  NEW_SESSION_RPC_WINDOW_MS,
  newSessionHandlers,
} from "../../../plugins/v3/official/mobile-bridge/src/newSession.ts";
import { unpairHandlers } from "../../../plugins/v3/official/mobile-bridge/src/unpairHandler.ts";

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
  return { handlers, calls, control, services };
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

test("agents.newSessionLog strips internal fields and only returns phone-safe summary", async () => {
  const { handlers } = makeHandlers({
    newSessionLog: async () => ({
      entries: [
        {
          at: 1_000,
          deviceId: "dev-1",
          pairedName: "My iPhone",
          dirId: "dir-1",
          dirLabel: "repo",
          dirPath: "~/repo",
          provider: "claudeCode",
          permissionMode: "default",
          sessionId: "sess-1",
          accepted: true,
          pending: false,
          textBytes: 12,
          textSha256Prefix: "deadbeef01234567",
          clientId: "cid-1",
        },
      ],
    }),
  });
  const res = await handlers["agents.newSessionLog"]({ limit: 10 }, fakeContext());
  assert.deepEqual(res, {
    entries: [
      {
        at: 1_000,
        dirLabel: "repo",
        dirPath: "~/repo",
        provider: "claudeCode",
        permissionMode: "default",
        accepted: true,
        pending: false,
      },
    ],
  });
});

test("bridge rate limits agents.newSession and read methods deterministically per device", async () => {
  let clock = 100_000;
  const { calls, services } = makeHandlers();
  const handlers = newSessionHandlers(services, { now: () => clock });
  const badPayload = { dirId: "dir-1", provider: "claudeCode", text: "   ", clientId: "cid-bad" };

  for (let i = 0; i < NEW_SESSION_RPC_MAX_PER_MIN; i += 1) {
    clock += 100;
    await assert.rejects(() => handlers["agents.newSession"](badPayload, fakeContext("dev-spam")), { code: "BAD_PARAMS" });
  }
  const throttled = await handlers["agents.newSession"](
    { dirId: "dir-1", provider: "claudeCode", text: "hello", clientId: "cid-over" },
    fakeContext("dev-spam"),
  );
  assert.equal(throttled.accepted, false);
  assert.equal(throttled.errorCode, "RATE_LIMITED");
  assert.equal(typeof throttled.retryAfterMs, "number");
  assert.equal(calls.length, 0);

  const otherPhone = await handlers["agents.newSession"](
    { dirId: "dir-1", provider: "claudeCode", text: "hello", clientId: "cid-other" },
    fakeContext("dev-other"),
  );
  assert.equal(otherPhone.accepted, true);

  clock += NEW_SESSION_RPC_WINDOW_MS + 1;
  const recovered = await handlers["agents.newSession"](
    { dirId: "dir-1", provider: "claudeCode", text: "hello", clientId: "cid-after" },
    fakeContext("dev-spam"),
  );
  assert.equal(recovered.accepted, true);

  for (let i = 0; i < NEW_SESSION_READ_MAX_PER_MIN; i += 1) {
    const opts = await handlers["agents.newSessionOptions"]({}, fakeContext("dev-read"));
    assert.equal(opts.allowed, true);
  }
  assert.deepEqual(await handlers["agents.newSessionOptions"]({}, fakeContext("dev-read")), { allowed: false });
  assert.deepEqual(await handlers["agents.newSessionLog"]({}, fakeContext("dev-read")), { entries: [] });
});

test("unpair, forgetNewSessionDevice failure warning, and pairing-code key swap trigger forgetDevice", async () => {
  const { calls, control } = makeHandlers();
  const unpair = unpairHandlers({ forget: () => undefined }, () => undefined, (id) => forgetNewSessionDevice(control, id));
  await unpair["device.unpair"]({}, fakeContext("dev-9"));
  assert.deepEqual(calls, [{ method: "forgetDevice", params: { deviceId: "dev-9" } }]);

  const warnings = [];
  const ok = await forgetNewSessionDevice(
    { forgetDevice: async () => { throw new Error("timeout"); } },
    "dev-fail",
    (msg) => warnings.push(msg),
  );
  assert.equal(ok, false);
  assert.equal(warnings.length, 1);

  const desktopId = await createIdentity();
  const phoneOld = await createIdentity();
  const phoneNew = await createIdentity();
  let clock = 50_000;
  const forgotten = [];
  const initialDevices = [
    { id: "dev-rekey", name: "Original Phone", publicKey: phoneOld.publicKey, pairedAt: 10_000, lastSeenAt: 10_000 },
  ];
  const tracker = createDeviceIdentityTracker(initialDevices, (id) => forgotten.push(id));
  const gateway = new DesktopGateway({
    identity: desktopId,
    desktop: { id: "desk-1", name: "My Mac" },
    devices: initialDevices,
    now: () => clock,
    onDevicesChanged: (list) => {
      tracker.update(list);
    },
  });
  const { token } = gateway.createPairingToken();
  const replies = [];
  const link = { id: "lan-1", kind: "lan", shared: false, send: (reply) => replies.push(reply), close: () => undefined };
  const attached = gateway.attach(link);
  const { envelope, state } = await createHello({
    identity: phoneNew,
    desktop: { id: "desk-1", publicKey: desktopId.publicKey, name: "My Mac" },
    deviceId: "dev-rekey",
    deviceName: "Replacement Phone",
    pairingToken: token,
    now: clock,
  });
  await attached.receive(envelope);
  assert.deepEqual(forgotten, []);
  const { channel } = await finishHello(state, replies.at(-1));
  await attached.receive(await channel.seal({ t: "ready" }));
  assert.deepEqual(forgotten, ["dev-rekey"]);
});
