import assert from "node:assert/strict";
import { after, before, test } from "node:test";
import { createIdentity, derivePushKey, DesktopGateway, openPush } from "../../../packages/mobile-client/src/index.mjs";
import { pushEnv, startFakeApns, startPushRelay, testKeys } from "../../../packages/mobile-relay/test/pushFakes.mjs";
import { DEFAULT_CONFIG } from "../../../plugins/v3/official/mobile-bridge/src/model.ts";
import { pushHandlers } from "../../../plugins/v3/official/mobile-bridge/src/pushHandlers.ts";
import { createPushNotifier } from "../../../plugins/v3/official/mobile-bridge/src/pushNotifier.ts";

const DESKTOP_ID = "desk-push-test-01";
const PHONE_ID = "phone-push-test-01";
const ROOM = "room-push-secret-room-id";
const DESKTOP_NAME = "Tixxin-MacBook-Pro";
const SECRETS = [DESKTOP_NAME, "rm -rf", "/Users/tixxin/secret-project", "Fix the login page", "sess-abc-123", "Claude", ROOM];
const keys = testKeys();
let apns;
let relay;
let apnsAnswer = () => ({ status: 200 });

before(async () => {
  apns = await startFakeApns((...args) => apnsAnswer(...args));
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

async function setup({ gatewayUrl = relay.base, sessions = [], pending } = {}) {
  const desktop = await createIdentity();
  const phone = await createIdentity();
  const saved = [];
  const gateway = new DesktopGateway({
    identity: desktop,
    desktop: { id: DESKTOP_ID },
    devices: [{ id: PHONE_ID, name: "iPhone", publicKey: phone.publicKey, pairedAt: 1, lastSeenAt: 1 }],
    onDevicesChanged: (list) => saved.push(list),
  });
  const sent = [];
  const fetchImpl = async (url, init) => {
    sent.push({ url: String(url), body: String(init.body) });
    return fetch(url, init);
  };
  const state = { sessions, pending };
  const config = { ...DEFAULT_CONFIG, enabled: true, pushGatewayUrl: gatewayUrl };
  const notifier = createPushNotifier({
    gateway: () => gateway,
    identity: desktop,
    desktopId: DESKTOP_ID,
    room: ROOM,
    desktopName: () => DESKTOP_NAME,
    config: () => config,
    accessCode: () => null,
    sessions: async () => ({ sessions: state.sessions }),
    ...(pending ? { pending: async () => (state.pending instanceof Error ? Promise.reject(state.pending) : state.pending) } : {}),
    schedule: (fn, ms) => {
      const timer = setTimeout(fn, ms);
      return () => clearTimeout(timer);
    },
    coalesceMs: 0,
    fetchImpl,
  });
  const handlers = pushHandlers(notifier);
  const call = (method, params, session = { data: new Map() }) => handlers[method](params, { deviceId: PHONE_ID, session, gateway });
  const connect = (data = new Map()) => {
    const session = { deviceId: PHONE_ID, link: { id: `link-${Math.random()}`, kind: "relay", shared: true }, verified: true, data };
    gateway.sessions.set(`${session.link.id}:${PHONE_ID}`, session);
    return session;
  };
  const pushKey = await derivePushKey(phone.keys.privateKey, desktop.publicKey);
  const open = (received) => openPush({ key: pushKey, deviceId: PHONE_ID, envelope: received.body.fuyu });
  return { gateway, notifier, call, connect, sent, saved, state, open };
}

const approval = (id) => ({ approval: { id, kind: "permission", agent: "claude", sessionId: "sess-abc-123", cwd: "/Users/tixxin/secret-project", toolName: "Bash", toolInput: { command: "rm -rf /Users/tixxin/secret-project/build" }, receivedAt: 1, canDecide: true }, at: 1 });

test("an approval reaches a closed app once, readable only by the phone, and is replaced when handled on the computer", async () => {
  const { gateway, notifier, call, sent, saved, open } = await setup();
  const token = "a1".repeat(32);
  const registered = await call("push.register", { platform: "apns", token, environment: "production", language: "zh-Hans", kinds: ["approval", "done", "error"] });
  assert.equal(registered.registered, true);
  assert.deepEqual(registered.kinds, ["approval", "done", "error"]);
  const stored = saved.at(-1)[0].push;
  assert.equal(stored.language, "zh");
  assert.equal(JSON.stringify(stored).includes(token), false);
  assert.deepEqual(await call("push.status", {}), { gateway: true, registered: true, kinds: ["approval", "done", "error"], expiresAt: stored.expiresAt });

  const start = apns.received.length;
  const began = Date.now();
  await notifier.approvalArrived(approval(7));
  await notifier.approvalArrived(approval(7));
  await waitFor(() => apns.received.length === start + 1, "the approval push");
  assert.ok(Date.now() - began < 10_000);
  const first = apns.received[start];
  assert.equal(first.headers[":path"], `/3/device/${token}`);
  assert.equal(first.headers["apns-priority"], "10");
  assert.equal(first.body.aps.sound, "default");
  assert.equal(first.body.aps["mutable-content"], 1);
  const shown = await open(first);
  assert.equal(shown.kind, "approval");
  assert.match(shown.title, /Tixxin-MacBook-Pro · Claude Code 等你批准/);
  assert.match(shown.body, /^Bash: rm -rf \/Users\/tixxin\/secret-project\/build/);
  assert.deepEqual(shown.open, { screen: "approval", provider: "claude", sessionId: "sess-abc-123", approvalId: "7" });

  await notifier.approvalClosed({ id: 7, reason: "decided", decision: "allow", at: 2 });
  await waitFor(() => apns.received.length === start + 2, "the closing push");
  const closing = apns.received[start + 1];
  assert.equal(closing.headers["apns-priority"], "5");
  assert.equal(closing.headers["apns-collapse-id"], first.headers["apns-collapse-id"]);
  assert.equal(closing.body.aps.sound, undefined);
  const closed = await open(closing);
  assert.notEqual(closed.id, shown.id);
  assert.deepEqual([closed.kind, closed.closes, closed.body], ["closed", shown.id, "已允许"]);
  await new Promise((resolve) => setTimeout(resolve, 100));
  assert.equal(apns.received.length, start + 2);

  const wire = [...sent.map((item) => item.body), ...apns.received.slice(start).map((item) => item.raw.toString("utf8"))].join("\n");
  assert.deepEqual(SECRETS.filter((secret) => wire.includes(secret)), []);
  assert.equal(gateway.listDevices()[0].push.grant, stored.grant);
});

test("a phone with the app open hears nothing; one that went to the background or is not connected does; an old phone is left alone while connected", async () => {
  const { notifier, call, connect } = await setup();
  await call("push.register", { platform: "apns", token: "b2".repeat(32), kinds: ["approval"] });
  const session = connect();
  assert.deepEqual(await call("push.presence", { foreground: true }, session), { foreground: true });
  const start = apns.received.length;
  await notifier.approvalArrived(approval(11));
  session.data.delete("pushForeground");
  await notifier.approvalArrived(approval(12));
  await new Promise((resolve) => setTimeout(resolve, 150));
  assert.equal(apns.received.length, start);
  await call("push.presence", { foreground: false }, session);
  await waitFor(() => apns.received.length === start + 2, "the pushes held back while the app was open");
  await notifier.approvalArrived(approval(13));
  await waitFor(() => apns.received.length === start + 3, "the background push");
  await assert.rejects(Promise.resolve().then(() => call("push.presence", {}, session)), /foreground/);
});

test("finished turns and errors follow the phone's switches, and the first look only sets the baseline", async () => {
  const sessions = [{ key: "claude:s1", provider: "claude", sessionId: "s1", title: "Fix the login page", light: "working", lastReply: "Working on it" }];
  const { notifier, call, state, open } = await setup({ sessions });
  await call("push.register", { platform: "apns", token: "c3".repeat(32), language: "en", kinds: ["error"] });
  const start = apns.received.length;
  await notifier.agentsChanged();
  state.sessions = [{ ...sessions[0], light: "done", lastReply: "Fixed it." }];
  await notifier.agentsChanged();
  state.sessions = [{ ...sessions[0], light: "failed", lastReply: "API error 500" }];
  await notifier.agentsChanged();
  await waitFor(() => apns.received.length === start + 1, "the error push");
  const shown = await open(apns.received[start]);
  assert.deepEqual([shown.kind, shown.title, shown.body], ["error", "Tixxin-MacBook-Pro · Fix the login page ran into an error", "API error 500"]);
  assert.deepEqual(shown.open, { screen: "session", provider: "claude", sessionId: "s1" });
});

test("without a push gateway nothing is registered or sent, and the phone is told why", async () => {
  const { notifier, call, sent, saved } = await setup({ gatewayUrl: "" });
  assert.deepEqual(await call("push.register", { platform: "apns", token: "d4".repeat(32), kinds: ["approval"] }), { registered: false, reason: "NO_GATEWAY" });
  assert.deepEqual(await call("push.status", {}), { gateway: false, registered: false });
  await notifier.approvalArrived(approval(21));
  assert.deepEqual([sent.length, saved.length], [0, 0]);
  await assert.rejects(Promise.resolve().then(() => call("push.register", { platform: "sms", token: "x".repeat(20) })), /platform/);
});

test("a token Apple calls gone removes the registration, and unpairing revokes the grant at the gateway", async () => {
  const { gateway, notifier, call, saved } = await setup();
  await call("push.register", { platform: "apns", token: "e5".repeat(32), kinds: ["approval"] });
  apnsAnswer = () => ({ status: 410, reason: "Unregistered" });
  try {
    await notifier.approvalArrived(approval(31));
    await waitFor(() => !gateway.listDevices()[0].push, "the registration to go");
    assert.equal(saved.at(-1)[0].push, undefined);
  } finally {
    apnsAnswer = () => ({ status: 200 });
  }

  await call("push.register", { platform: "apns", token: "f6".repeat(32), kinds: ["approval"] });
  const grant = gateway.listDevices()[0].push.grant;
  await notifier.forget(gateway.listDevices()[0]);
  gateway.revoke(PHONE_ID);
  const replay = await relay.post("/v1/wake", { grant, ts: Date.now(), nonce: "n".repeat(16), kind: "alert", envelope: { v: 1, d: DESKTOP_ID, n: "i".repeat(16), c: "c".repeat(32) }, ttlSeconds: 60, mac: "m".repeat(43) });
  assert.equal(replay.status, 410);
});

test("closing an approval that was never pushed sends nothing, and unregister revokes the grant", async () => {
  const { gateway, notifier, call, connect } = await setup();
  await call("push.register", { platform: "apns", token: "07".repeat(32), kinds: ["approval"] });
  const start = apns.received.length;
  await notifier.approvalClosed({ id: 999, reason: "decided", decision: "allow", at: 1 });
  const session = connect();
  await call("push.presence", { foreground: true }, session);
  await notifier.approvalArrived(approval(41));
  await notifier.approvalClosed({ id: 41, reason: "decided", decision: "deny", at: 2 });
  await call("push.presence", { foreground: false }, session);
  await new Promise((resolve) => setTimeout(resolve, 150));
  assert.equal(apns.received.length, start);

  const grant = gateway.listDevices()[0].push.grant;
  assert.deepEqual(await call("push.unregister", {}), { registered: false });
  assert.equal(gateway.listDevices()[0].push, undefined);
  await waitFor(async () => {
    const check = await relay.post("/v1/wake", { grant, ts: Date.now(), nonce: `u${Math.random().toString(36).slice(2)}`.padEnd(16, "0"), kind: "alert", envelope: { v: 1, d: DESKTOP_ID, n: "i".repeat(16), c: "c".repeat(32) }, ttlSeconds: 60, mac: "m".repeat(43) });
    return check.status === 410;
  }, "unregister to revoke grant");
});

test("approvals that arrived while the app was open are sent once when it goes to the background or the link drops, and only if still waiting", async () => {
  const { gateway, notifier, call, connect, state, open } = await setup({ pending: [51, 52, 53] });
  await call("push.register", { platform: "apns", token: "18".repeat(32), kinds: ["approval"] });
  const session = connect();
  await call("push.presence", { foreground: true }, session);
  const start = apns.received.length;
  for (const id of [51, 52, 53]) await notifier.approvalArrived(approval(id));
  await notifier.backfill();
  await new Promise((resolve) => setTimeout(resolve, 100));
  assert.equal(apns.received.length, start);

  state.pending = [51, 53];
  await call("push.presence", { foreground: false }, session);
  await waitFor(() => apns.received.length === start + 2, "the held back pushes");
  const ids = [];
  for (const received of apns.received.slice(start)) ids.push((await open(received)).open.approvalId);
  assert.deepEqual(ids.sort(), ["51", "53"]);

  await notifier.backfill();
  await call("push.presence", { foreground: false }, session);
  await new Promise((resolve) => setTimeout(resolve, 100));
  assert.equal(apns.received.length, start + 2);

  await call("push.presence", { foreground: true }, session);
  await notifier.approvalArrived(approval(54));
  state.pending = [54];
  gateway.sessions.clear();
  await notifier.backfill();
  await waitFor(() => apns.received.length === start + 3, "the push after the link dropped");
  assert.equal((await open(apns.received[start + 2])).open.approvalId, "54");
});

test("held back approvals stay quiet when the list of waiting ones cannot be read, and closing one that went out replaces it", async () => {
  const { notifier, call, connect, state, open } = await setup({ pending: [61] });
  await call("push.register", { platform: "apns", token: "29".repeat(32), kinds: ["approval"] });
  const session = connect();
  await call("push.presence", { foreground: true }, session);
  const start = apns.received.length;
  await notifier.approvalArrived(approval(61));
  state.pending = new Error("desktop is busy");
  await call("push.presence", { foreground: false }, session);
  await new Promise((resolve) => setTimeout(resolve, 100));
  assert.equal(apns.received.length, start);
  state.pending = [61];
  await notifier.backfill();
  await waitFor(() => apns.received.length === start + 1, "the push once the list could be read");
  await notifier.approvalClosed({ id: 61, reason: "decided", decision: "allow", at: 3 });
  await waitFor(() => apns.received.length === start + 2, "the closing push");
  assert.equal((await open(apns.received[start + 1])).kind, "closed");
});

test("question approvals preserve top-level questions through pushNotifier so the lock screen shows the prompt", async () => {
  const { notifier, call, open } = await setup();
  await call("push.register", { platform: "apns", token: "31".repeat(32), environment: "production", language: "zh-CN", kinds: ["approval"] });
  const start = apns.received.length;
  await notifier.approvalArrived({
    approval: {
      id: 71,
      kind: "question",
      agent: "claude",
      sessionId: "sess-q-1",
      toolName: "AskUserQuestion",
      toolInput: {},
      questions: [{ question: "本次发布要不要跳过构建缓存？", multiSelect: false, allowCustom: true, options: [{ label: "跳过" }] }],
    },
    at: 1,
  });
  await waitFor(() => apns.received.length === start + 1, "the question push");
  const shown = await open(apns.received[start]);
  assert.equal(shown.title, "Tixxin-MacBook-Pro · Claude Code 有问题问你");
  assert.equal(shown.body, "本次发布要不要跳过构建缓存？");
});
