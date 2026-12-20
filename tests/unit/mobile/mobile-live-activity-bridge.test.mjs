import assert from "node:assert/strict";
import { test } from "node:test";
import { createIdentity } from "../../../packages/mobile-client/src/index.mjs";
import {
  createLiveActivityController,
  LIVE_BACKOFF_BASE_MS,
  LIVE_HIGH_PRIORITY_HOURLY_CAP,
  LIVE_REMOTE_MIN_INTERVAL_MS,
  selectLiveSnapshot,
} from "../../../plugins/v3/official/mobile-bridge/src/liveActivity.ts";
import { applyLiveToken } from "../../../plugins/v3/official/mobile-bridge/src/liveActivityBridge.ts";
import { createPushNotifier } from "../../../plugins/v3/official/mobile-bridge/src/pushNotifier.ts";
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

test("bridge live controller throttles same-session remote updates to 5 min, increments seq, omits alert, and degrades on old relay", async () => {
  let clock = 1_770_000_000_000;
  const timers = [];
  const apnsSent = [];
  let apnsAnswer = { status: "ok" };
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
    deliverFcm: async () => ({ status: "ok" }),
  });

  await controller.sync([{ key: "c:1", provider: "claudeCode", sessionId: "1", title: null, light: "working", activityKind: "reading", turnStartedAt: clock }], []);
  assert.equal(apnsSent.length, 1);
  assert.equal(apnsSent[0].meta.priority, 5);
  assert.equal(apnsSent[0].payload.category, "reading");
  assert.equal(apnsSent[0].payload.seq, 1);
  assert.equal(apnsSent[0].meta.alert, undefined);

  clock += 30_000;
  await controller.sync([{ key: "c:1", provider: "claudeCode", sessionId: "1", title: null, light: "working", activityKind: "editing", turnStartedAt: clock - 30_000 }], []);
  assert.equal(apnsSent.length, 1);
  assert.equal(timers.length, 1);
  assert.equal(timers[0].ms, LIVE_REMOTE_MIN_INTERVAL_MS - 30_000);

  clock += LIVE_REMOTE_MIN_INTERVAL_MS;
  await timers[0].run();
  assert.equal(apnsSent.length, 2);
  assert.equal(apnsSent[1].payload.category, "editing");
  assert.equal(apnsSent[1].payload.seq, 2);

  clock += 1_000;
  await controller.sync([{ key: "c:1", provider: "claudeCode", sessionId: "1", title: null, light: "done" }], []);
  assert.equal(apnsSent.at(-1).meta.event, "end");
  assert.equal(apnsSent.at(-1).payload.state, "done");
  assert.equal(apnsSent.at(-1).payload.seq, 3);
  assert.ok(apnsSent.at(-1).meta.dismissalDate > Math.floor(clock / 1000));

  for (let i = 0; i < LIVE_HIGH_PRIORITY_HOURLY_CAP + 2; i += 1) {
    clock += 1_000;
    const sid = `urgent-${i}`;
    await controller.sync(
      [{ key: `c:${sid}`, provider: "claudeCode", sessionId: sid, title: null, light: "needs", pendingApprovals: 1 }],
      [{ id: i + 1, kind: "permission", agent: "claudeCode", sessionId: sid }],
    );
  }
  const urgentPriorities = apnsSent.slice(2).map((item) => item.meta.priority);
  assert.equal(urgentPriorities.filter((p) => p === 10).length, LIVE_HIGH_PRIORITY_HOURLY_CAP);
  assert.equal(urgentPriorities.at(-1), 5);
  assert.equal(apnsSent.every((item) => item.meta.alert === undefined), true);

  apnsAnswer = { status: "relay-unsupported" };
  clock += 1_000;
  await controller.sync([{ key: "c:99", provider: "claudeCode", sessionId: "99", title: null, light: "working", activityKind: "running" }], []);
  assert.equal(controller.isRelayUnsupported("phone-1"), true);
  const countBefore = apnsSent.length;
  clock += LIVE_REMOTE_MIN_INTERVAL_MS;
  await controller.sync([{ key: "c:99", provider: "claudeCode", sessionId: "99", title: null, light: "working", activityKind: "searching" }], []);
  assert.equal(apnsSent.length, countBefore);
});

test("bridge live controller skips remote push when phone is connected and applies exponential backoff on 429", async () => {
  let clock = 1_770_000_000_000;
  let connected = true;
  let outcome = { status: "ok" };
  const sent = [];
  const device = makeDevice();

  const controller = createLiveActivityController({
    schedule: () => () => undefined,
    now: () => clock,
    newId: () => "live-id-2",
    desktopName: () => "Dev Mac",
    isDeviceConnected: () => connected,
    activeDevices: () => [{ device, push: device.push }],
    deliverApns: async (_dev, payload) => {
      sent.push(payload);
      return outcome;
    },
    deliverFcm: async () => ({ status: "ok" }),
  });

  await controller.sync([{ key: "c:1", provider: "claudeCode", sessionId: "1", title: null, light: "working", activityKind: "reading" }], []);
  assert.equal(sent.length, 0);

  connected = false;
  outcome = { status: "rate-limited", retryAfterSeconds: 45 };
  await controller.sync([{ key: "c:1", provider: "claudeCode", sessionId: "1", title: null, light: "working", activityKind: "reading" }], []);
  assert.equal(sent.length, 1);
  assert.equal(controller.backoffUntilOf("phone-1"), clock + 45_000);

  clock += 44_000;
  await controller.sync([{ key: "c:1", provider: "claudeCode", sessionId: "1", title: null, light: "working", activityKind: "editing" }], []);
  assert.equal(sent.length, 1);

  clock += 2_000;
  outcome = { status: "rate-limited", retryAfterSeconds: 10 };
  await controller.sync([{ key: "c:1", provider: "claudeCode", sessionId: "1", title: null, light: "working", activityKind: "editing" }], []);
  assert.equal(sent.length, 2);
  assert.equal(controller.backoffUntilOf("phone-1"), clock + LIVE_BACKOFF_BASE_MS * 2);

  clock += LIVE_BACKOFF_BASE_MS * 2 + 1_000;
  outcome = { status: "ok" };
  await controller.sync([{ key: "c:1", provider: "claudeCode", sessionId: "1", title: null, light: "working", activityKind: "running" }], []);
  assert.equal(sent.length, 3);
  assert.equal(controller.backoffUntilOf("phone-1"), 0);
});

test("pushNotifier isolates live queue from approval alerts, keeps approvals sending during live 429 backoff, and cleans stale live prefs", async () => {
  let clock = 1_770_000_000_000;
  const identity = await createIdentity();
  const phoneIdentity = await createIdentity();
  const device = makeDevice({
    id: "phone-001",
    publicKey: phoneIdentity.publicKey,
    push: {
      platform: "fcm",
      environment: "production",
      language: "zh",
      kinds: ["approval", "attention", "done", "error"],
      live: { enabled: true, level: "basic", supported: true },
      liveActivity: {
        activityId: "act-old",
        environment: "production",
        grant: "g1.oldlive",
        salt: "c2FsdA",
        gateway: "https://old.example",
        expiresAt: clock + 60_000,
        registeredAt: clock - 1_000,
      },
      grant: "g1.push",
      salt: "c2FsdA",
      gateway: "https://relay.example",
      expiresAt: clock + 3_600_000,
      registeredAt: clock - 1_000,
    },
  });
  const devices = [device];
  let gatewayUrl = "https://relay.example";
  const calls = [];
  let releaseLive = null;
  let liveStarted = null;
  const liveStartedPromise = new Promise((resolve) => { liveStarted = resolve; });
  const alertWaiters = [];
  const nextAlert = () => new Promise((resolve) => { alertWaiters.push(resolve); });
  let liveRevoked = null;
  const liveRevokedPromise = new Promise((resolve) => { liveRevoked = resolve; });
  let liveMode = "hang";

  const gateway = {
    listDevices: () => devices,
    activeSessions: () => [],
    patchDevice: (id, patch) => {
      const target = devices.find((item) => item.id === id);
      if (!target) return null;
      Object.assign(target, patch);
      return target;
    },
  };

  const notifier = createPushNotifier({
    gateway: () => gateway,
    identity,
    desktopId: "desktop-01",
    room: "room-1",
    desktopName: () => "Dev Mac",
    config: () => ({
      enabled: true,
      port: 24800,
      lan: true,
      discoverable: false,
      relayMode: "custom",
      relayUrl: "wss://relay.example",
      allowDesktopControl: false,
      keepAwake: false,
      desktopName: "Dev Mac",
      pushMode: "custom",
      pushGatewayUrl: gatewayUrl,
    }),
    accessCode: () => null,
    sessions: async () => ({
      sessions: [{ key: "c:1", provider: "claudeCode", sessionId: "1", title: null, light: "working", activityKind: "reading" }],
    }),
    schedule: () => () => undefined,
    now: () => clock,
    fetchImpl: async (url, init) => {
      const target = String(url);
      const body = init?.body ? JSON.parse(String(init.body)) : {};
      calls.push({ url: target, body });
      if (target.endsWith("/v1/push/grant")) {
        return new Response(JSON.stringify({ grant: "g1.newpush", expiresAt: clock + 3_600_000 }), { status: 200 });
      }
      if (target.endsWith("/v1/push/revoke")) {
        if (body.grant === "g1.oldlive") liveRevoked?.();
        return new Response(JSON.stringify({ revoked: true }), { status: 200 });
      }
      if (body.kind === "live") {
        liveStarted?.();
        if (liveMode === "hang") {
          await new Promise((resolve) => { releaseLive = resolve; });
        }
        if (liveMode === "429") {
          return new Response(JSON.stringify({ code: "RATE_LIMIT", bucket: "push_live_hourly" }), {
            status: 429,
            headers: { "retry-after": "120" },
          });
        }
      }
      if (body.kind === "alert") {
        alertWaiters.shift()?.(body);
      }
      return new Response(JSON.stringify({ ok: true }), { status: 200 });
    },
  });

  await notifier.agentsChanged();
  await liveStartedPromise;
  const firstAlert = nextAlert();
  await notifier.approvalArrived({ id: 7, kind: "permission", agent: "claudeCode", sessionId: "1", toolName: "Bash", toolInput: {} });
  await firstAlert;
  const alertCalls = calls.filter((c) => c.url.endsWith("/v1/wake") && c.body.kind === "alert");
  assert.equal(alertCalls.length, 1);

  liveMode = "429";
  releaseLive?.();

  const secondAlert = nextAlert();
  await notifier.approvalArrived({ id: 8, kind: "permission", agent: "claudeCode", sessionId: "1", toolName: "Bash", toolInput: {} });
  await secondAlert;
  const alertCallsAfter = calls.filter((c) => c.url.endsWith("/v1/wake") && c.body.kind === "alert");
  assert.equal(alertCallsAfter.length, 2);

  gatewayUrl = "https://relay2.example";
  await notifier.register("phone-001", {
    platform: "fcm",
    token: "fcm-token-12345678",
    environment: "production",
    language: "zh",
    kinds: ["approval"],
  });
  await liveRevokedPromise;
  assert.equal(device.push.live, undefined);
  assert.equal(device.push.liveActivity, undefined);
  const revokes = calls.filter((c) => c.url.endsWith("/v1/push/revoke"));
  assert.equal(revokes.some((c) => c.body.grant === "g1.oldlive"), true);

  notifier.stop();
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
