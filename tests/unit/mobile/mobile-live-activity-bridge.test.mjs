import assert from "node:assert/strict";
import { test } from "node:test";
import {
  applyLiveToken,
  createLiveActivityController,
  LIVE_COALESCE_MS,
  LIVE_HIGH_PRIORITY_HOURLY_CAP,
  selectLiveSnapshot,
} from "../../../plugins/v3/official/mobile-bridge/src/liveActivity.ts";
import { readLiveTokenParams, readRegisterParams } from "../../../plugins/v3/official/mobile-bridge/src/pushRecord.ts";

function makeDevice(overrides = {}) {
  return {
    id: "phone-1",
    name: "iPhone",
    publicKey: "pk",
    pairedAt: 1,
    lastSeenAt: 1,
    push: {
      platform: "apns",
      environment: "sandbox",
      language: "zh",
      kinds: ["approval", "attention", "done", "error"],
      live: { enabled: true, level: "basic", supported: true },
      liveActivity: {
        activityId: "act-1",
        environment: "sandbox",
        grant: "g1.live",
        salt: "c2FsdA",
        gateway: "https://relay.example",
        expiresAt: 9_999_999_999_000,
        registeredAt: 1,
      },
      grant: "g1.push",
      salt: "c2FsdA",
      gateway: "https://relay.example",
      expiresAt: 9_999_999_999_000,
      registeredAt: 1,
    },
    ...overrides,
  };
}

test("bridge selectLiveSnapshot redacts secrets in level=title and omits title in level=basic", () => {
  const now = 1_770_000_000_000;
  const sessions = [{
    key: "claudeCode:s1",
    provider: "claudeCode",
    sessionId: "s1",
    title: "Use sk-ant-1234567890abcdef12345 to deploy",
    light: "working",
    activityKind: "running",
    turnStartedAt: now - 5_000,
  }];
  const basic = selectLiveSnapshot({ sessions, desktopName: "Dev Mac", level: "basic", now });
  assert.equal(basic?.title, undefined);
  assert.equal(basic?.category, "running");

  const titled = selectLiveSnapshot({ sessions, desktopName: "Dev Mac", level: "title", now });
  assert.ok(titled?.title?.includes("[REDACTED]"));
  assert.equal(titled?.title?.includes("sk-ant-"), false);
});

test("bridge live controller coalesces category changes within 15s, caps high-priority pushes, and degrades on old relay", async () => {
  let clock = 1_770_000_000_000;
  const timers = [];
  const apnsSent = [];
  let apnsAnswer = "ok";
  const device = makeDevice();

  const controller = createLiveActivityController({
    schedule: (run, ms) => {
      const entry = { run, ms, cancelled: false };
      timers.push(entry);
      return () => { entry.cancelled = true; };
    },
    now: () => clock,
    newId: () => "live-id-1",
    desktopName: () => "Dev Mac",
    activeDevices: () => [{ device, push: device.push }],
    deliverApns: async (_dev, payload, meta) => {
      apnsSent.push({ payload, meta });
      return apnsAnswer;
    },
    deliverFcm: async () => "ok",
  });

  await controller.sync([{ key: "c:1", provider: "claudeCode", sessionId: "1", title: null, light: "working", activityKind: "reading", turnStartedAt: clock }], []);
  assert.equal(apnsSent.length, 1);
  assert.equal(apnsSent[0].meta.priority, 5);
  assert.equal(apnsSent[0].payload.category, "reading");

  clock += 3_000;
  await controller.sync([{ key: "c:1", provider: "claudeCode", sessionId: "1", title: null, light: "working", activityKind: "editing", turnStartedAt: clock - 3_000 }], []);
  assert.equal(apnsSent.length, 1);
  assert.equal(timers.length, 1);
  assert.equal(timers[0].ms, LIVE_COALESCE_MS - 3_000);

  clock += LIVE_COALESCE_MS;
  await timers[0].run();
  assert.equal(apnsSent.length, 2);
  assert.equal(apnsSent[1].payload.category, "editing");

  for (let i = 0; i < LIVE_HIGH_PRIORITY_HOURLY_CAP + 2; i += 1) {
    clock += 1_000;
    await controller.sync(
      [{ key: "c:1", provider: "claudeCode", sessionId: "1", title: null, light: "needs", pendingApprovals: 1 }],
      [{ id: i + 1, kind: "permission", agent: "claudeCode", sessionId: "1" }],
    );
  }
  const urgentPriorities = apnsSent.slice(2).map((item) => item.meta.priority);
  assert.equal(urgentPriorities.filter((p) => p === 10).length, LIVE_HIGH_PRIORITY_HOURLY_CAP);
  assert.equal(urgentPriorities.at(-1), 5);

  clock += 1_000;
  await controller.sync([{ key: "c:1", provider: "claudeCode", sessionId: "1", title: null, light: "done" }], []);
  assert.equal(apnsSent.at(-1).meta.event, "end");
  assert.equal(apnsSent.at(-1).payload.state, "done");
  assert.ok(apnsSent.at(-1).meta.dismissalDate > Math.floor(clock / 1000));

  apnsAnswer = "relay-unsupported";
  clock += 1_000;
  await controller.sync([{ key: "c:1", provider: "claudeCode", sessionId: "1", title: null, light: "working", activityKind: "running" }], []);
  assert.equal(controller.isRelayUnsupported("phone-1"), true);
  const countBefore = apnsSent.length;
  clock += 20_000;
  await controller.sync([{ key: "c:1", provider: "claudeCode", sessionId: "1", title: null, light: "working", activityKind: "searching" }], []);
  assert.equal(apnsSent.length, countBefore);
});

test("push.liveToken validates params, isolates purpose=la grant, handles old relay 400 and clears on empty token", async () => {
  assert.throws(() => readLiveTokenParams({ activityId: "bad id", token: "a".repeat(32) }));
  assert.throws(() => readLiveTokenParams({ activityId: "act-1", token: "short" }));
  assert.equal(readLiveTokenParams({ activityId: "act-1", token: "" }).token, "");
  assert.equal(readRegisterParams({ platform: "apns", token: "a".repeat(32) }).live, undefined);

  let device = makeDevice();
  delete device.push.liveActivity;
  const grantCalls = [];
  const revoked = [];
  let syncCalls = 0;

  const oldRelay = await applyLiveToken({
    device,
    gatewayUrl: "https://relay.example",
    room: "room-1",
    now: 1000,
    params: { activityId: "act-1", token: "a".repeat(64), environment: "sandbox" },
    patch: (push) => { device = { ...device, push }; },
    grant: async (params) => {
      grantCalls.push(params);
      return { salt: "c2FsdA", result: { ok: false, status: 400, code: "UNEXPECTED_FIELD" } };
    },
    revokeLive: async (reg) => { revoked.push(reg); },
    onRelayUnsupported: () => undefined,
    onCleared: () => undefined,
    onRegistered: async () => { syncCalls += 1; },
  });
  assert.deepEqual(oldRelay, { registered: false, reason: "RELAY_TOO_OLD" });
  assert.equal(grantCalls[0].purpose, "la");

  const ok = await applyLiveToken({
    device,
    gatewayUrl: "https://relay.example",
    room: "room-1",
    now: 1000,
    params: { activityId: "act-2", token: "b".repeat(64), environment: "sandbox", frequentPushes: true },
    patch: (push) => { device = { ...device, push }; },
    grant: async () => ({ salt: "c2FsdDI", result: { ok: true, status: 200, grant: "g1.newlive", expiresAt: 5000 } }),
    revokeLive: async (reg) => { revoked.push(reg); },
    onRelayUnsupported: () => undefined,
    onCleared: () => undefined,
    onRegistered: async () => { syncCalls += 1; },
  });
  assert.equal(ok.registered, true);
  assert.equal(syncCalls, 1);
  assert.equal(device.push.liveActivity?.grant, "g1.newlive");

  const cleared = await applyLiveToken({
    device,
    gatewayUrl: "https://relay.example",
    room: "room-1",
    now: 2000,
    params: { activityId: "act-2", token: "", environment: "sandbox" },
    patch: (push) => { device = { ...device, push }; },
    grant: async () => ({ salt: "", result: { ok: false, status: 500 } }),
    revokeLive: async (reg) => { revoked.push(reg); },
    onRelayUnsupported: () => undefined,
    onCleared: () => undefined,
    onRegistered: async () => undefined,
  });
  assert.deepEqual(cleared, { registered: false });
  assert.equal(device.push.liveActivity, undefined);
  assert.equal(revoked.length, 1);
  assert.equal(revoked[0].grant, "g1.newlive");
});
