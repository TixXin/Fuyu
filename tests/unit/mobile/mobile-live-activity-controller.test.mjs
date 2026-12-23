import assert from "node:assert/strict";
import { test } from "node:test";
import "./phoneRuntime.mjs";

const {
  createLiveActivityController,
  RECONNECT_RESYNC_MIN_INTERVAL_MS,
} = await import("../../../src/mobile/src/push/liveActivityController.ts");
const { createPrefsStore } = await import("../../../src/mobile/src/push/prefs.ts");
const { runPresentedCleanup } = await import("../../../src/mobile/src/push/pushSync.ts");

const NOW = 1_770_000_000_000;
const DESK = "desk-live-01";

const tick = () => new Promise((resolve) => setImmediate(resolve));
async function settle() {
  for (let i = 0; i < 20; i += 1) await tick();
}

function deferred() {
  let resolve;
  const promise = new Promise((r) => { resolve = r; });
  return { promise, resolve };
}

function makeRig({ platform = "android", reconnectThrottleMs = RECONNECT_RESYNC_MIN_INTERVAL_MS } = {}) {
  let clock = NOW;
  let seq = 0;
  let appActive = true;
  const timers = [];
  const connListeners = new Set();
  const appListeners = new Set();
  const rpcListeners = new Map();
  const nativeCalls = [];
  let sessions = [{ provider: "cursor", sessionId: "s-run", title: "Work", light: "working", turnStartedAt: NOW - 10_000, activityKind: "reading" }];
  let approvals = [];
  let computer = { id: DESK, state: "online", epoch: 1, paired: { desktop: { name: "Fake Mac" } } };
  let startResult = { ok: true, activityId: `${platform}-${DESK}` };
  let updateResult = true;
  let sessionsGate = null;
  let endGate = null;

  const prefs = createPrefsStore({ read: async () => ({ enabled: true }), write: async () => undefined });
  const rpc = {
    request: async (method) => {
      if (method === "agents.sessions") {
        if (sessionsGate) {
          const gate = sessionsGate;
          sessionsGate = null;
          await gate.promise;
        }
        return { sessions: sessions.map((item) => ({ ...item })) };
      }
      if (method === "approvals.list") return { approvals: approvals.map((item) => ({ ...item })) };
      if (method === "push.liveOrder") return { boot: "boot-1", seq: ++seq };
      return {};
    },
    on: (event, listener) => {
      const set = rpcListeners.get(event) ?? new Set();
      set.add(listener);
      rpcListeners.set(event, set);
      return () => set.delete(listener);
    },
  };

  const controller = createLiveActivityController({
    platform,
    now: () => clock,
    schedule: (run, ms) => {
      const entry = { run, ms, cancelled: false };
      timers.push(entry);
      return () => { entry.cancelled = true; };
    },
    appActive: () => appActive,
    subscribeApp: (listener) => {
      appListeners.add(listener);
      return () => appListeners.delete(listener);
    },
    isDev: true,
    reconnectThrottleMs,
    connection: {
      subscribe: (listener) => {
        connListeners.add(listener);
        return () => connListeners.delete(listener);
      },
      snapshot: () => ({ demo: false, computers: [{ ...computer }] }),
      rpcFor: (id) => (id === DESK && computer.state === "online" ? rpc : null),
    },
    prefs,
    native: {
      liveSupported: () => ({ supported: true, enabled: true, frequentPushes: true }),
      startLiveActivity: async (payload) => {
        nativeCalls.push({ op: "start", payload });
        return startResult;
      },
      updateLiveActivity: async (payload) => {
        nativeCalls.push({ op: "update", payload });
        return updateResult;
      },
      endLiveActivity: async (payload) => {
        nativeCalls.push({ op: "end", payload });
        if (endGate) {
          const gate = endGate;
          endGate = null;
          await gate.promise;
        }
        return true;
      },
    },
  });

  const notifyConn = () => {
    for (const listener of connListeners) listener();
  };
  const emitRpc = (event) => {
    for (const listener of rpcListeners.get(event) ?? []) listener();
  };

  return {
    controller,
    prefs,
    nativeCalls,
    timers,
    advance: (ms) => { clock += ms; },
    setSessions: (next) => { sessions = next; },
    setApprovals: (next) => { approvals = next; },
    setUpdateResult: (next) => { updateResult = next; },
    setStartResult: (next) => { startResult = next; },
    setAppActive: (next) => {
      appActive = next;
      for (const listener of appListeners) listener(next ? "active" : "background");
    },
    holdNextSessions: () => {
      sessionsGate = deferred();
      return sessionsGate;
    },
    holdNextEnd: () => {
      endGate = deferred();
      return endGate;
    },
    drop: () => {
      computer = { ...computer, state: "offline" };
      notifyConn();
    },
    reconnect: () => {
      computer = { ...computer, state: "online", epoch: computer.epoch + 1 };
      notifyConn();
    },
    emitRpc,
  };
}

test("android reconnect resyncs active live notification once immediately and throttles rapid reconnect flaps", async () => {
  const rig = makeRig({ platform: "android", reconnectThrottleMs: 30_000 });
  await rig.prefs.load();
  rig.controller.start();
  await settle();
  assert.deepEqual(rig.nativeCalls.map((c) => c.op), ["start"]);
  assert.equal(rig.nativeCalls[0].payload.seq, 1);

  rig.advance(1_000);
  rig.drop();
  await settle();
  assert.equal(rig.nativeCalls.length, 1);

  rig.advance(2_000);
  rig.reconnect();
  await settle();
  assert.deepEqual(rig.nativeCalls.map((c) => c.op), ["start", "update"]);
  assert.equal(rig.nativeCalls[1].payload.seq, 2);

  rig.advance(5_000);
  rig.drop();
  rig.reconnect();
  await settle();
  assert.equal(rig.nativeCalls.length, 2);
  const pending = rig.timers.filter((t) => !t.cancelled);
  assert.equal(pending.length, 1);
  assert.equal(pending[0].ms, 25_000);

  rig.advance(25_000);
  pending[0].run();
  await settle();
  assert.deepEqual(rig.nativeCalls.map((c) => c.op), ["start", "update", "update"]);
  assert.equal(rig.nativeCalls[2].payload.seq, 3);

  rig.controller.stop();
});

test("android reconnect respects dismissed turn without forcing start, while iOS falls back to start when native activity is gone", async () => {
  const android = makeRig({ platform: "android" });
  await android.prefs.load();
  android.controller.start();
  await settle();
  android.setUpdateResult(false);
  android.advance(1_000);
  android.drop();
  android.reconnect();
  await settle();
  assert.deepEqual(android.nativeCalls.map((c) => c.op), ["start", "update"]);
  android.controller.stop();

  const ios = makeRig({ platform: "ios" });
  await ios.prefs.load();
  ios.controller.start();
  await settle();
  ios.setUpdateResult(false);
  ios.advance(1_000);
  ios.drop();
  ios.reconnect();
  await settle();
  assert.deepEqual(ios.nativeCalls.map((c) => c.op), ["start", "update", "start"]);
  ios.controller.stop();
});

test("clear followed by start within 3 seconds never drops start even when endLiveActivity or sessions fetch is still in flight", async () => {
  const rig = makeRig({ platform: "android" });
  await rig.prefs.load();
  rig.controller.start();
  await settle();
  assert.deepEqual(rig.nativeCalls.map((c) => c.op), ["start"]);

  const endGate = rig.holdNextEnd();
  rig.setSessions([]);
  rig.emitRpc("agents.changed");
  await settle();
  assert.deepEqual(rig.nativeCalls.map((c) => c.op), ["start", "end"]);

  rig.advance(1_500);
  rig.setSessions([{ provider: "cursor", sessionId: "s-run", title: "Work", light: "working", turnStartedAt: NOW - 10_000, activityKind: "reading" }]);
  rig.emitRpc("agents.changed");
  await settle();
  assert.equal(rig.nativeCalls.length, 2);

  endGate.resolve();
  await settle();
  assert.deepEqual(rig.nativeCalls.map((c) => c.op), ["start", "end", "start"]);
  assert.equal(rig.nativeCalls[2].payload.seq, 2);

  rig.advance(2_000);
  rig.setSessions([]);
  rig.emitRpc("agents.changed");
  await settle();
  assert.deepEqual(rig.nativeCalls.map((c) => c.op), ["start", "end", "start", "end"]);

  rig.advance(2_000);
  rig.setSessions([{ provider: "cursor", sessionId: "s-run", title: "Work", light: "working", turnStartedAt: NOW, activityKind: "reading" }]);
  rig.emitRpc("agents.changed");
  await settle();
  assert.deepEqual(rig.nativeCalls.map((c) => c.op), ["start", "end", "start", "end", "start"]);
  assert.equal(rig.nativeCalls[4].payload.seq, 3);

  rig.controller.stop();
});

test("android runPresentedCleanup dismissAll triggers onDismissAll and restores active live progress immediately even inside reconnect throttle window", async () => {
  const rig = makeRig({ platform: "android", reconnectThrottleMs: 30_000 });
  await rig.prefs.load();
  rig.controller.start();
  await settle();

  rig.advance(1_000);
  rig.drop();
  rig.reconnect();
  await settle();
  assert.deepEqual(rig.nativeCalls.map((c) => c.op), ["start", "update"]);

  rig.advance(500);
  let dismissedAll = 0;
  await runPresentedCleanup({
    system: {
      platform: "fcm",
      environment: "sandbox",
      language: () => "zh",
      permission: async () => "granted",
      request: async () => "granted",
      token: async () => "tok",
      onToken: () => () => undefined,
      presented: async () => [],
      dismiss: async () => undefined,
      dismissAll: async () => { dismissedAll += 1; },
      setBadge: async () => undefined,
      showLocal: async () => undefined,
      openSettings: async () => undefined,
    },
    prefs: rig.prefs.get(),
    permission: "granted",
    appState: "active",
    computers: [{ id: DESK, state: "online" }],
    knownIds: () => ({ [DESK]: [] }),
    viewing: null,
    onDismissAll: () => rig.controller.onNotificationsCleared(),
  });
  await settle();
  assert.equal(dismissedAll, 1);
  assert.deepEqual(rig.nativeCalls.map((c) => c.op), ["start", "update", "update"]);
  assert.equal(rig.nativeCalls[2].payload.seq, 3);

  rig.controller.stop();
});

test("real state change inside reconnect throttle window cancels pending resync timer, and disabling live mid-start still ends cleanly", async () => {
  const rig = makeRig({ platform: "android", reconnectThrottleMs: 30_000 });
  await rig.prefs.load();
  rig.controller.start();
  await settle();
  rig.advance(1_000);
  rig.drop();
  rig.reconnect();
  await settle();
  assert.deepEqual(rig.nativeCalls.map((c) => c.op), ["start", "update"]);

  rig.advance(2_000);
  rig.drop();
  rig.reconnect();
  await settle();
  const pending = rig.timers.filter((t) => !t.cancelled);
  assert.equal(pending.length, 1);

  rig.advance(1_000);
  rig.setSessions([{ provider: "cursor", sessionId: "s-run", title: "Work", light: "working", turnStartedAt: NOW - 10_000, activityKind: "editing" }]);
  rig.emitRpc("agents.changed");
  await settle();
  assert.equal(pending[0].cancelled, true);
  assert.deepEqual(rig.nativeCalls.map((c) => c.op), ["start", "update", "update"]);
  assert.equal(rig.nativeCalls[2].payload.category, "editing");

  const gate = rig.holdNextSessions();
  rig.setSessions([]);
  rig.emitRpc("agents.changed");
  await settle();
  rig.advance(1_000);
  rig.setSessions([{ provider: "cursor", sessionId: "s-run", title: "Work", light: "working", turnStartedAt: NOW - 10_000, activityKind: "running" }]);
  rig.emitRpc("agents.changed");
  gate.resolve();
  await settle();
  assert.equal(rig.nativeCalls.at(-1).op, "update");
  assert.equal(rig.nativeCalls.at(-1).payload.category, "running");

  const gate2 = rig.holdNextSessions();
  rig.emitRpc("agents.changed");
  await settle();
  await rig.prefs.update((cur) => ({ ...cur, live: { [DESK]: { enabled: false, level: "basic" } } }));
  gate2.resolve();
  await settle();
  assert.equal(rig.nativeCalls.at(-1).op, "end");

  rig.controller.stop();
});


test("an old failed session in the list does not end live progress, only a failure of the session on screen does", async () => {
  const stale = { provider: "gemini", sessionId: "s-old-fail", title: "Old", light: "failed", updatedAt: NOW - 3_600_000 };
  const work = (activityKind) => ({ provider: "cursor", sessionId: "s-run", title: "Work", light: "working", turnStartedAt: NOW - 10_000, activityKind });
  const rig = makeRig({ platform: "android" });
  rig.setSessions([stale, work("reading")]);
  await rig.prefs.load();
  rig.controller.start();
  await settle();
  for (const kind of ["editing", "running", "searching"]) {
    rig.setSessions([stale, work(kind)]);
    rig.emitRpc("agents.changed");
    await settle();
  }
  assert.deepEqual(rig.nativeCalls.map((c) => c.op), ["start", "update", "update", "update"]);
  assert.equal(rig.nativeCalls.at(-1).payload.state, "working");

  rig.setSessions([stale, { ...work("searching"), light: "failed" }]);
  rig.emitRpc("agents.changed");
  await settle();
  assert.equal(rig.nativeCalls.at(-1).op, "end");
  rig.controller.stop();

  const ios = makeRig({ platform: "ios" });
  ios.setSessions([stale, work("reading")]);
  await ios.prefs.load();
  ios.controller.start();
  await settle();
  ios.setSessions([stale, { ...work("reading"), light: "done" }]);
  ios.emitRpc("agents.changed");
  await settle();
  assert.equal(ios.nativeCalls.at(-1).op, "end");
  assert.equal(ios.nativeCalls.at(-1).payload.state, "done");
  ios.controller.stop();
});
