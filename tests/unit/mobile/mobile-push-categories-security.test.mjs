import assert from "node:assert/strict";
import { after, before, test } from "node:test";
import { createIdentity, derivePushKey, DesktopGateway, openPush } from "../../../packages/mobile-client/src/index.mjs";
import { pushEnv, startFakeApns, startPushRelay, testKeys } from "../../../packages/mobile-relay/test/pushFakes.mjs";
import { DEFAULT_CONFIG } from "../../../plugins/v3/official/mobile-bridge/src/model.ts";
import { pushHandlers } from "../../../plugins/v3/official/mobile-bridge/src/pushHandlers.ts";
import { createPushNotifier } from "../../../plugins/v3/official/mobile-bridge/src/pushNotifier.ts";

const DESKTOP_ID = "desk-push-sec-01";
const PHONE_A = "phone-push-sec-a1";
const PHONE_B = "phone-push-sec-b2";
const ROOM = "room-push-sec-room";
const DESKTOP_NAME = "Secret-Workstation";
const SECRETS = [
  DESKTOP_NAME,
  "secret-session-alpha",
  "secret-session-beta",
  "Deploy prod secret token",
  "Private reply text",
  "Claude Code",
  "Codex",
  ROOM,
];
const keys = testKeys();
let apns;
let relay;

before(async () => {
  apns = await startFakeApns(() => ({ status: 200 }));
  relay = await startPushRelay({ env: pushEnv(keys), apns });
});

after(async () => {
  await relay.relay.close();
  await apns.close();
});

async function waitFor(check, what) {
  for (let i = 0; i < 150; i += 1) {
    if (await check()) return;
    await new Promise((resolve) => setTimeout(resolve, 20));
  }
  assert.fail(`timed out waiting for ${what}`);
}

function fakeClock(startAt = Date.now()) {
  let current = startAt;
  const timers = [];
  return {
    now: () => current,
    schedule: (fn, ms) => {
      const entry = { fn, due: current + ms, cancelled: false };
      timers.push(entry);
      return () => {
        entry.cancelled = true;
      };
    },
    async advance(ms) {
      current += ms;
      for (const entry of [...timers]) {
        if (!entry.cancelled && entry.due <= current) {
          entry.cancelled = true;
          await entry.fn();
        }
      }
      await new Promise((resolve) => setImmediate(resolve));
    },
  };
}

async function setup({ sessions = [], coalesceMs = 0, cooldownMs = 15_000, clock } = {}) {
  const desktop = await createIdentity();
  const phoneA = await createIdentity();
  const phoneB = await createIdentity();
  const gateway = new DesktopGateway({
    identity: desktop,
    desktop: { id: DESKTOP_ID },
    devices: [
      { id: PHONE_A, name: "Phone A", publicKey: phoneA.publicKey, pairedAt: 1, lastSeenAt: 1 },
      { id: PHONE_B, name: "Phone B", publicKey: phoneB.publicKey, pairedAt: 1, lastSeenAt: 1 },
    ],
  });
  const sent = [];
  const quotaNeeds = [];
  const state = { sessions };
  const config = { ...DEFAULT_CONFIG, enabled: true, pushGatewayUrl: relay.base };
  const notifier = createPushNotifier({
    gateway: () => gateway,
    identity: desktop,
    desktopId: DESKTOP_ID,
    room: ROOM,
    desktopName: () => DESKTOP_NAME,
    config: () => config,
    accessCode: () => null,
    sessions: async () => ({ sessions: state.sessions }),
    schedule: clock ? clock.schedule : (fn, ms) => {
      const timer = setTimeout(fn, ms);
      return () => clearTimeout(timer);
    },
    now: clock ? clock.now : undefined,
    coalesceMs,
    cooldownMs,
    onNeedsQuota: (needed) => quotaNeeds.push(needed),
    fetchImpl: async (url, init) => {
      sent.push({ url: String(url), body: String(init.body) });
      return fetch(url, init);
    },
  });
  const handlers = pushHandlers(notifier);
  const call = (deviceId, method, params, session = { data: new Map() }) => handlers[method](params, { deviceId, session, gateway });
  const connect = (deviceId, data = new Map()) => {
    const session = { deviceId, link: { id: `link-${Math.random()}`, kind: "relay", shared: true }, verified: true, data };
    gateway.sessions.set(`${session.link.id}:${deviceId}`, session);
    return session;
  };
  const keyA = await derivePushKey(phoneA.keys.privateKey, desktop.publicKey);
  const keyB = await derivePushKey(phoneB.keys.privateKey, desktop.publicKey);
  const openA = (received) => openPush({ key: keyA, deviceId: PHONE_A, envelope: received.body.fuyu });
  const openB = (received) => openPush({ key: keyB, deviceId: PHONE_B, envelope: received.body.fuyu });
  return { gateway, notifier, call, connect, sent, state, openA, openB, quotaNeeds };
}

test("security: untrusted push.register, push.setPrefs and push.presence inputs are rejected and device preferences stay isolated", async () => {
  const { gateway, call, connect } = await setup();
  const tooMany = Array.from({ length: 201 }, (_, i) => ({ provider: "claudeCode", sessionId: `s-${i}` }));
  await assert.rejects(
    Promise.resolve().then(() => call(PHONE_A, "push.register", { platform: "apns", token: "a1".repeat(32), kinds: ["approval"], mutedSessions: tooMany, prefsVersion: 2 })),
    { code: "BAD_PARAMS" },
  );
  for (const badMuted of [
    "not-an-array",
    [{ provider: "../etc", sessionId: "s1" }],
    [{ provider: "claudeCode", sessionId: "../secret" }],
    [{ provider: "claudeCode", sessionId: "bad\nid" }],
    [{ provider: "bad space", sessionId: "s1" }],
  ]) {
    await assert.rejects(
      Promise.resolve().then(() => call(PHONE_A, "push.register", { platform: "apns", token: "a1".repeat(32), kinds: ["approval"], mutedSessions: badMuted, prefsVersion: 2 })),
      { code: "BAD_PARAMS" },
    );
  }
  await call(PHONE_A, "push.register", { platform: "apns", token: "a1".repeat(32), kinds: ["approval", "attention", "done", "error"], mutedSessions: [], prefsVersion: 2 });
  await call(PHONE_B, "push.register", { platform: "apns", token: "b2".repeat(32), kinds: ["approval", "attention", "done", "error"], mutedSessions: [], prefsVersion: 2 });
  await call(PHONE_A, "push.setPrefs", { deviceId: PHONE_B, mutedSessions: [{ provider: "claudeCode", sessionId: "secret-session-alpha" }] });
  assert.equal(gateway.listDevices().find((d) => d.id === PHONE_A).push.mutedSessions.length, 1);
  assert.deepEqual(gateway.listDevices().find((d) => d.id === PHONE_B).push.mutedSessions ?? [], []);

  const sessionA = connect(PHONE_A);
  for (const badViewing of ["s1", { provider: "../etc", sessionId: "s1" }, { provider: "claudeCode", sessionId: "a\rb" }, { provider: "claudeCode" }]) {
    await assert.rejects(
      Promise.resolve().then(() => call(PHONE_A, "push.presence", { foreground: true, viewing: badViewing }, sessionA)),
      { code: "BAD_PARAMS" },
    );
  }

  await call(PHONE_A, "push.unregister", {});
  assert.equal(gateway.listDevices().find((d) => d.id === PHONE_A).push, undefined);
});

test("four categories, per-session mute, active viewing suppression, and blind server fixed copy work end-to-end", async () => {
  const sessions = [
    { key: "claudeCode:secret-session-alpha", provider: "claudeCode", sessionId: "secret-session-alpha", title: "Deploy prod secret token", light: "working", lastReply: "Private reply text" },
    { key: "codex:secret-session-beta", provider: "codex", sessionId: "secret-session-beta", title: "Beta task", light: "working", lastReply: "Beta reply" },
  ];
  const { notifier, call, connect, sent, state, openA } = await setup({ sessions });
  await call(PHONE_A, "push.register", {
    platform: "apns",
    token: "c3".repeat(32),
    language: "zh-CN",
    kinds: ["attention"],
    mutedSessions: [{ provider: "claude", sessionId: "secret-session-alpha" }],
    prefsVersion: 2,
  });
  await notifier.agentsChanged();
  const start = apns.received.length;

  state.sessions = [
    { ...sessions[0], light: "yourTurn" },
    { ...sessions[1], light: "done" },
  ];
  await notifier.agentsChanged();
  await new Promise((resolve) => setTimeout(resolve, 120));
  assert.equal(apns.received.length, start);

  await call(PHONE_A, "push.setPrefs", {
    kinds: ["approval", "attention", "done", "error"],
    mutedSessions: [],
    prefsVersion: 2,
  });
  const liveA = connect(PHONE_A);
  await call(PHONE_A, "push.presence", { foreground: true, viewing: { provider: "claudeCode", sessionId: "secret-session-alpha" } }, liveA);

  state.sessions = [
    { ...sessions[0], light: "working" },
    { ...sessions[1], light: "working" },
  ];
  await notifier.agentsChanged();
  state.sessions = [
    { ...sessions[0], light: "yourTurn" },
    { ...sessions[1], light: "yourTurn" },
  ];
  await notifier.agentsChanged();
  await waitFor(() => apns.received.length === start + 1, "unviewed session attention push");
  const pushed = apns.received[start];
  const plain = await openA(pushed);
  assert.equal(plain.kind, "attention");
  assert.deepEqual(plain.open, { screen: "session", provider: "codex", sessionId: "secret-session-beta" });
  assert.deepEqual(pushed.body.aps.alert, { "title-loc-key": "fuyu.push.title", "loc-key": "fuyu.push.body" });
  assert.equal((pushed.headers["apns-collapse-id"] ?? "").includes("secret-session-beta"), false);

  await call(PHONE_A, "push.presence", { foreground: false }, liveA);
  const wire = [...sent.map((item) => item.body), ...apns.received.slice(start).map((item) => item.raw.toString("utf8"))].join("\n");
  assert.deepEqual(SECRETS.filter((secret) => wire.includes(secret)), []);
});

test("burst transitions coalesce into one alert, cooldown updates stay silent, and quota exhausted sends error notice", async () => {
  const clock = fakeClock(Date.now());
  const sessions = [
    { key: "claudeCode:s-burst", provider: "claudeCode", sessionId: "s-burst", title: "Burst job", light: "working", lastReply: "step 1" },
  ];
  const { notifier, call, state, openA, quotaNeeds } = await setup({ sessions, coalesceMs: 1500, cooldownMs: 15_000, clock });
  await call(PHONE_A, "push.register", {
    platform: "apns",
    token: "d4".repeat(32),
    language: "zh-CN",
    kinds: ["attention", "done", "error"],
    mutedSessions: [],
    prefsVersion: 2,
  });
  assert.equal(quotaNeeds.at(-1), true);
  await notifier.agentsChanged();
  const start = apns.received.length;

  state.sessions = [{ ...sessions[0], light: "done", lastReply: "done text" }];
  await notifier.agentsChanged();
  await clock.advance(400);
  state.sessions = [{ ...sessions[0], light: "failed", lastReply: "boom" }];
  await notifier.agentsChanged();
  assert.equal(apns.received.length, start);
  await clock.advance(1200);
  await waitFor(() => apns.received.length === start + 1, "coalesced error push");
  const first = apns.received[start];
  assert.equal(first.headers["apns-priority"], "10");
  assert.equal(first.body.aps.sound, "default");
  assert.equal((await openA(first)).kind, "error");

  state.sessions = [{ ...sessions[0], light: "working" }];
  await notifier.agentsChanged();
  state.sessions = [{ ...sessions[0], light: "yourTurn", lastReply: "next turn" }];
  await notifier.agentsChanged();
  await clock.advance(1600);
  await waitFor(() => apns.received.length === start + 2, "cooldown update push");
  const second = apns.received[start + 1];
  assert.equal(second.headers["apns-collapse-id"], first.headers["apns-collapse-id"]);
  assert.equal(second.headers["apns-priority"], "5");
  assert.equal(second.body.aps.sound, undefined);

  await notifier.quotaAlert({ provider: "claudeCode", level: "low", window: "fiveHour", used: 82, resetsAt: clock.now() + 3600_000, at: clock.now() });
  await new Promise((resolve) => setTimeout(resolve, 60));
  assert.equal(apns.received.length, start + 2);

  await notifier.quotaAlert({ provider: "claudeCode", level: "exhausted", window: "fiveHour", used: 100, resetsAt: clock.now() + 3600_000, at: clock.now() });
  await waitFor(() => apns.received.length === start + 3, "quota exhausted push");
  const quotaPush = await openA(apns.received[start + 2]);
  assert.equal(quotaPush.kind, "error");
  assert.match(quotaPush.title, /Claude Code 额度用完/);
  assert.match(quotaPush.body, /额度用完/);

  await call(PHONE_A, "push.setPrefs", { kinds: ["approval"], prefsVersion: 2 });
  assert.equal(quotaNeeds.at(-1), false);
});

test("legacy phone registration keeps attention under done, and resuming work cancels pending coalesced alerts", async () => {
  const clock = fakeClock(Date.now());
  const sessions = [
    { key: "codex:s-legacy", provider: "codex", sessionId: "s-legacy", title: "Legacy check", light: "working", lastReply: "working" },
  ];
  const { notifier, call, state, openA } = await setup({ sessions, coalesceMs: 1500, clock });
  await call(PHONE_A, "push.register", { platform: "apns", token: "e5".repeat(32), language: "en", kinds: ["approval", "done", "error"] });
  await notifier.agentsChanged();
  const start = apns.received.length;

  state.sessions = [{ ...sessions[0], light: "done", lastReply: "brief pause" }];
  await notifier.agentsChanged();
  await clock.advance(400);
  state.sessions = [{ ...sessions[0], light: "working" }];
  await notifier.agentsChanged();
  await clock.advance(2000);
  await new Promise((resolve) => setTimeout(resolve, 60));
  assert.equal(apns.received.length, start);

  state.sessions = [{ ...sessions[0], light: "yourTurn", lastReply: "Your turn now" }];
  await notifier.agentsChanged();
  await clock.advance(1600);
  await waitFor(() => apns.received.length === start + 1, "legacy attention push");
  const shown = await openA(apns.received[start]);
  assert.equal(shown.kind, "attention");
  assert.equal(shown.title, "Secret-Workstation · Legacy check is waiting for your reply");
});

test("Q-61: muting a session suppresses attention, done, and error but still delivers approval alerts", async () => {
  const sessions = [
    { key: "claudeCode:s-muted-appr", provider: "claudeCode", sessionId: "s-muted-appr", title: "Muted approval job", light: "working", lastReply: "working" },
  ];
  const { notifier, call, state, openA } = await setup({ sessions, coalesceMs: 0 });
  await call(PHONE_A, "push.register", {
    platform: "apns",
    token: "f6".repeat(32),
    language: "zh-CN",
    kinds: ["approval", "attention", "done", "error"],
    mutedSessions: [{ provider: "claude", sessionId: "s-muted-appr" }],
    prefsVersion: 2,
  });
  await notifier.agentsChanged();
  const start = apns.received.length;

  for (const light of ["yourTurn", "done", "failed"]) {
    state.sessions = [{ ...sessions[0], light: "working" }];
    await notifier.agentsChanged();
    state.sessions = [{ ...sessions[0], light }];
    await notifier.agentsChanged();
  }
  await new Promise((resolve) => setTimeout(resolve, 120));
  assert.equal(apns.received.length, start, "attention, done, and error stay muted for a muted session");

  await notifier.approvalArrived({
    approval: {
      id: 6101,
      kind: "permission",
      agent: "claudeCode",
      sessionId: "s-muted-appr",
      toolName: "Bash",
      toolInput: { command: "pnpm test" },
    },
  });
  await waitFor(() => apns.received.length === start + 1, "approval alert for muted session");
  const opened = await openA(apns.received[start]);
  assert.equal(opened.kind, "approval");
  assert.equal(opened.open.approvalId, "6101");

  await call(PHONE_A, "push.setPrefs", { kinds: ["attention", "done", "error"], mutedSessions: [{ provider: "claudeCode", sessionId: "s-muted-appr" }], prefsVersion: 2 });
  await notifier.approvalArrived({
    approval: {
      id: 6102,
      kind: "permission",
      agent: "claudeCode",
      sessionId: "s-muted-appr",
      toolName: "Bash",
      toolInput: { command: "pnpm check" },
    },
  });
  await new Promise((resolve) => setTimeout(resolve, 120));
  assert.equal(apns.received.length, start + 1, "turning off approval category switch still suppresses approvals");
});
