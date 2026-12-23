import assert from "node:assert/strict";
import { test } from "node:test";
import "./phoneRuntime.mjs";
import { createLiveOrder } from "../../../plugins/v3/official/mobile-bridge/src/liveOrder.ts";
import { createLiveActivityController } from "../../../plugins/v3/official/mobile-bridge/src/liveActivity.ts";
import { createLiveBridge } from "../../../plugins/v3/official/mobile-bridge/src/liveActivityBridge.ts";
import { pushHandlers } from "../../../plugins/v3/official/mobile-bridge/src/pushHandlers.ts";
import { sealLivePush, openLivePush } from "../../../packages/mobile-client/src/index.mjs";
import { addApproval, createHandlers, createState } from "../../../scripts/mobile/fake-desktop/handlers.mjs";
import { runLiveCommand } from "../../../scripts/mobile/fake-desktop/liveActivity.mjs";

const { acceptLiveOrder, selectPhoneLiveState } = await import("../../../src/mobile/src/push/liveActivityModel.ts");

const NOW = 1_770_000_000_000;

function makeDevice() {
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
  };
}

const working = (kind = "reading") => [{ key: "c:1", provider: "claudeCode", sessionId: "1", title: null, light: "working", activityKind: kind, turnStartedAt: NOW }];

function makeController(extra = {}) {
  let clock = NOW;
  const timers = [];
  const sent = [];
  const device = makeDevice();
  const controller = createLiveActivityController({
    schedule: (run, ms) => {
      const entry = { run, ms };
      timers.push(entry);
      return () => undefined;
    },
    now: () => clock,
    newId: () => "boot-aaaaaaaa",
    desktopName: () => "Dev Mac",
    activeDevices: () => [{ device, push: device.push }],
    deliverApns: async (_dev, payload, meta) => {
      sent.push({ payload, meta });
      return extra.outcome?.() ?? { status: "ok" };
    },
    deliverFcm: async () => ({ status: "ok" }),
    ...extra.deps,
  });
  return { controller, timers, sent, device, advance: (ms) => { clock += ms; } };
}

test("createLiveOrder hands out a monotonic seq under one boot id and a restart gets a new boot id with seq from 1", () => {
  let n = 0;
  const first = createLiveOrder(() => `boot-${++n}`);
  assert.deepEqual(first.next(), { boot: "boot-1", seq: 1 });
  assert.deepEqual(first.next(), { boot: "boot-1", seq: 2 });
  const restarted = createLiveOrder(() => `boot-${++n}`);
  assert.deepEqual(restarted.next(), { boot: "boot-2", seq: 1 });
});

test("remote live pushes and the phone's local order requests draw from the same seq source", async () => {
  const { controller, sent } = makeController();
  const localA = controller.nextOrder();
  await controller.sync(working(), []);
  const localB = controller.nextOrder();
  assert.equal(localA.boot, sent[0].payload.boot);
  assert.equal(localB.boot, sent[0].payload.boot);
  assert.equal(sent[0].payload.seq, localA.seq + 1);
  assert.equal(localB.seq, sent[0].payload.seq + 1);
});

test("every remote attempt takes a fresh seq even when the relay did not answer ok", async () => {
  let answer = { status: "failed" };
  const { controller, sent, advance } = makeController({ outcome: () => answer });
  await controller.sync(working(), []);
  advance(1_000);
  answer = { status: "ok" };
  await controller.sync(working("editing"), []);
  assert.equal(sent.length, 2);
  assert.ok(sent[1].payload.seq > sent[0].payload.seq);
});

test("a phone that is connected in the foreground gets no remote push; going to background or disconnecting resends the latest state once", async () => {
  let local = true;
  const { controller, sent } = makeController({ deps: { isDeviceConnected: () => local } });
  await controller.sync(working(), []);
  assert.equal(sent.length, 0);
  local = false;
  await controller.resync();
  assert.equal(sent.length, 1);
  assert.equal(sent[0].payload.category, "reading");
  await controller.resync();
  assert.equal(sent.length, 1);
});

test("resync after going away still honours the 5 minute per-session throttle", async () => {
  let local = false;
  const { controller, sent, timers, advance } = makeController({ deps: { isDeviceConnected: () => local } });
  await controller.sync(working("reading"), []);
  assert.equal(sent.length, 1);
  local = true;
  advance(10_000);
  await controller.sync(working("editing"), []);
  assert.equal(sent.length, 1);
  local = false;
  advance(10_000);
  await controller.resync();
  assert.equal(sent.length, 1);
  assert.equal(timers.length, 1);
});

test("createLiveBridge treats only a connected foreground phone as local", async () => {
  const device = makeDevice();
  const sessions = [{ deviceId: "phone-1", data: new Map([["pushForeground", true]]) }];
  const sent = [];
  const bridge = createLiveBridge({
    gateway: () => ({ listDevices: () => [device], activeSessions: () => sessions, patchDevice: () => device }),
    room: "room-1",
    desktopName: () => "Dev Mac",
    schedule: () => () => undefined,
    now: () => NOW,
    delivery: {
      url: () => "https://relay.example",
      newId: () => "boot-bbbbbbbb",
      grant: async () => ({ salt: "s", result: { ok: true, status: 200 } }),
      deliverLiveApns: async (_d, payload) => { sent.push(payload); return { status: "ok" }; },
      deliverLiveFcm: async () => ({ status: "ok" }),
      revokeLiveGrant: async () => undefined,
    },
    activeRegistration: (push) => push ?? null,
  });
  await bridge.sync(working(), []);
  assert.equal(sent.length, 0);
  sessions[0].data.set("pushForeground", false);
  await bridge.resync();
  assert.equal(sent.length, 1);
  sessions.length = 0;
  await bridge.sync(working("editing"), []);
  assert.equal(sent.length, 1);
});

test("push.liveOrder returns the notifier's next boot and seq and validates nothing else", () => {
  const order = createLiveOrder(() => "boot-cccccccc");
  const handlers = pushHandlers({ nextLiveOrder: () => order.next(), liveResync: () => undefined, backfill: async () => undefined });
  assert.deepEqual(handlers["push.liveOrder"]({}, { deviceId: "phone-1" }), { boot: "boot-cccccccc", seq: 1 });
  assert.deepEqual(handlers["push.liveOrder"]({}, { deviceId: "phone-1" }), { boot: "boot-cccccccc", seq: 2 });
});

test("push.presence going to background or coming back asks the live queue to resync", () => {
  const calls = [];
  const handlers = pushHandlers({ nextLiveOrder: () => ({ boot: "b", seq: 1 }), liveResync: () => calls.push("resync"), backfill: async () => undefined });
  const session = { data: new Map() };
  handlers["push.presence"]({ foreground: false }, { deviceId: "phone-1", session });
  handlers["push.presence"]({ foreground: true }, { deviceId: "phone-1", session });
  assert.deepEqual(calls, ["resync", "resync"]);
});

test("live push envelopes carry the boot id and reject malformed ones", async () => {
  const key = new Uint8Array(32).fill(7);
  const base = { ts: NOW, seq: 3, boot: "boot-dddddddd", state: "working", agent: "Claude Code", category: "running", count: 0, startedAt: NOW, computer: "Mac" };
  const envelope = await sealLivePush({ key, desktopId: "desktop-0001", deviceId: "phone-0001", payload: base });
  const opened = await openLivePush({ key, deviceId: "phone-0001", envelope });
  assert.equal(opened.boot, "boot-dddddddd");
  await assert.rejects(() => sealLivePush({ key, desktopId: "desktop-0001", deviceId: "phone-0001", payload: { ...base, boot: 5 } }), { code: "BAD_PAYLOAD" });
});

test("acceptLiveOrder keeps one watermark per boot: local then remote, remote after a desktop restart, and old boots both work", () => {
  const empty = { boot: "", seq: 0, ts: 0 };
  const local = acceptLiveOrder(empty, { boot: "A", seq: 40, ts: 1000 }, true);
  assert.deepEqual(local.state, { boot: "A", seq: 40, ts: 1000 });

  const staleSameBoot = acceptLiveOrder(local.state, { boot: "A", seq: 39, ts: 2000 });
  assert.equal(staleSameBoot.accepted, false);
  const duplicate = acceptLiveOrder(local.state, { boot: "A", seq: 40, ts: 2000 });
  assert.equal(duplicate.accepted, false);
  const next = acceptLiveOrder(local.state, { boot: "A", seq: 41, ts: 1500 });
  assert.equal(next.accepted, true);

  const restarted = acceptLiveOrder(next.state, { boot: "B", seq: 1, ts: 3000 });
  assert.equal(restarted.accepted, true);
  assert.deepEqual(restarted.state, { boot: "B", seq: 1, ts: 3000 });
  assert.equal(acceptLiveOrder(restarted.state, { boot: "B", seq: 1, ts: 3100 }).accepted, false);

  assert.equal(acceptLiveOrder(next.state, { seq: 5, ts: 100 }).accepted, false);
  assert.equal(acceptLiveOrder({ boot: "A", seq: 9, ts: 5000 }, { ts: 4000 }).accepted, false);
  assert.equal(acceptLiveOrder({ boot: "", seq: 0, ts: 5000 }, { boot: "A", seq: 1, ts: 4000 }).accepted, true);
});

test("after a 429 backoff the controller wakes itself and delivers the end state that arrived during the backoff", async () => {
  let answer = { status: "ok" };
  const { controller, sent, timers, advance } = makeController({ outcome: () => answer });
  await controller.sync(working("reading"), []);
  assert.equal(sent.length, 1);

  advance(301_000);
  answer = { status: "rate-limited", retryAfterSeconds: 45 };
  await controller.sync(working("editing"), []);
  assert.equal(sent.length, 2);
  assert.equal(timers.at(-1).ms, 45_000);

  answer = { status: "ok" };
  advance(10_000);
  await controller.sync([{ key: "c:1", provider: "claudeCode", sessionId: "1", title: null, light: "done" }], []);
  assert.equal(sent.length, 2);

  advance(40_000);
  await timers.at(-1).run();
  assert.equal(sent.length, 3);
  assert.equal(sent[2].meta.event, "end");
});

test("after switching protagonist and clearing all sessions, restarting the previous session within 3s is not blocked by the prior 5-minute throttle", async () => {
  const { controller, sent, advance } = makeController();
  await controller.sync(working("reading"), []);
  assert.equal(sent.length, 1);

  advance(1_000);
  await controller.sync(
    [
      ...working("reading"),
      { key: "c:2", provider: "claudeCode", sessionId: "2", title: null, light: "needs", pendingApprovals: 1 },
    ],
    [{ id: 9, kind: "permission", agent: "claudeCode", sessionId: "2" }],
  );
  assert.equal(sent.length, 2);

  advance(1_000);
  await controller.sync([], []);
  assert.equal(sent.length, 3);
  assert.equal(sent[2].meta.event, "end");

  advance(2_000);
  await controller.sync(working("reading"), []);
  assert.equal(sent.length, 4);
  assert.equal(sent[3].meta.event, "update");
  assert.equal(sent[3].payload.open?.sessionId, "1");
});

test("an old failed session in the list does not end remote live progress, only a failure of the session on screen does", async () => {
  const stale = { key: "g:old", provider: "gemini", sessionId: "old", title: null, light: "failed", updatedAt: NOW - 3_600_000 };
  const { controller, sent, advance } = makeController();
  await controller.sync([stale, ...working("reading")], []);
  advance(301_000);
  await controller.sync([stale, ...working("editing")], []);
  assert.deepEqual(sent.map((item) => [item.meta.event, item.payload.state]), [["update", "working"], ["update", "working"]]);

  advance(1_000);
  await controller.sync([stale, { ...working("editing")[0], light: "failed" }], []);
  assert.equal(sent.at(-1).meta.event, "end");
  assert.equal(sent.at(-1).payload.state, "error");
  assert.equal(sent.at(-1).payload.open?.sessionId, "1");
});

test("fake-desktop live done and error end every active session without throwing", async () => {
  const state = createState("normal", "Fake Mac");
  let emitted = 0;
  const events = { sessions: () => { emitted += 1; } };
  const handlers = createHandlers(state, events);

  const doneMsg = runLiveCommand(state, events, addApproval, "done");
  assert.match(doneMsg, /done/);
  assert.equal(emitted, 1);
  assert.equal(state.approvals.length, 0);
  const afterDone = await handlers["agents.sessions"]();
  assert.equal(
    afterDone.sessions.some((item) => item.light === "working" || item.light === "needs" || item.light === "yourTurn"),
    false,
  );

  runLiveCommand(state, events, addApproval, "clear");
  const errorMsg = runLiveCommand(state, events, addApproval, "error");
  assert.match(errorMsg, /error/);
  const afterError = await handlers["agents.sessions"]();
  assert.equal(afterError.sessions.some((item) => item.light === "failed"), true);
  assert.equal(
    afterError.sessions.some((item) => item.light === "working" || item.light === "needs" || item.light === "yourTurn"),
    false,
  );
});

test("fake-desktop live question asks from the session it is attached to, so the phone shows a question instead of an approval", async () => {
  const state = createState("normal", "Fake Mac");
  const events = { sessions: () => undefined };
  const handlers = createHandlers(state, events);
  runLiveCommand(state, events, addApproval, "clear");
  runLiveCommand(state, events, addApproval, "question");
  const { sessions } = await handlers["agents.sessions"]();
  const { approvals } = await handlers["approvals.list"]();
  const shown = selectPhoneLiveState({ desktopName: "Fake Mac", sessions, approvals, level: "basic", now: Date.now() });
  assert.equal(shown?.sessionId, "s-ask");
  assert.equal(shown?.state, "question");
});
