import assert from "node:assert/strict";
import { test } from "node:test";
import "./phoneRuntime.mjs";
import { buildFakePushEvent, createFakePush } from "../../../scripts/mobile/fake-desktop/push.mjs";

const { createPushController } = await import("../../../src/mobile/src/push/controller.ts");
const { createPrefsStore, isSessionMutedInPrefs, MAX_MUTED_SESSIONS, toggleMutedSession } = await import("../../../src/mobile/src/push/prefs.ts");
const { decideForegroundPresentation, sameViewingTarget } = await import("../../../src/mobile/src/push/foregroundPolicy.ts");
const { planCleanup } = await import("../../../src/mobile/src/push/cleanup.ts");

const tick = () => new Promise((resolve) => setImmediate(resolve));
async function settle() {
  for (let i = 0; i < 20; i += 1) await tick();
}

function makeRig({ oldDesktop = false, demo = false, keepAlive = false, stored = { enabled: true } } = {}) {
  const log = [];
  const state = { app: "active", pending: { "desk-aaaaaa": [] }, running: false, presented: [] };
  const events = new Map();
  const computers = [
    { id: "desk-aaaaaa", state: "online", epoch: 1, name: "Studio" },
    { id: "desk-bbbbbb", state: "online", epoch: 1, name: "Laptop" },
  ];
  const writes = [];
  const prefs = createPrefsStore({ read: async () => stored, write: async (value) => void writes.push(value) });
  const controller = createPushController({
    connection: {
      subscribe: () => () => undefined,
      computers: () => computers.map((item) => ({ ...item })),
      isDemo: () => demo,
      rpcFor: (id) => ({
        request: async (method, params = {}) => {
          log.push({ id, method, params });
          if (oldDesktop && method === "push.setPrefs") throw Object.assign(new Error("unknown"), { code: "UNKNOWN_METHOD" });
          if (method === "push.register") return { registered: true, expiresAt: Date.now() + 86_400_000 * 30 };
          if (method === "approvals.list") return { approvals: state.pending[id] ?? [] };
          return {};
        },
        on: (event, listener) => {
          events.set(`${id}:${event}`, listener);
          return () => events.delete(`${id}:${event}`);
        },
      }),
    },
    system: {
      platform: "apns",
      environment: "sandbox",
      language: () => "zh",
      permission: async () => "granted",
      request: async () => "granted",
      token: async () => "tok-phone-test-001",
      onToken: () => () => undefined,
      presented: async () => state.presented,
      dismiss: async (ids) => void log.push({ method: "dismiss", ids }),
      dismissAll: async () => undefined,
      setBadge: async () => undefined,
      showLocal: async (notice) => void log.push({ method: "local", notice }),
      openSettings: async () => undefined,
    },
    prefs,
    keepAlive: keepAlive ? { start: () => void (state.running = true), stop: () => void (state.running = false), running: () => state.running } : null,
    app: { state: () => state.app, subscribe: () => () => undefined },
    now: () => Date.now(),
    schedule: () => () => undefined,
    localText: (_lang, computer, item) => ({ title: `${computer} 等你`, body: item.toolName }),
  });
  return { controller, log, state, events, writes, calls: (method) => log.filter((item) => item.method === method) };
}

test("per-session mute normalizes provider aliases, enforces cap, syncs via push.setPrefs, and tolerates older desktops", async () => {
  let list = [];
  list = toggleMutedSession(list, "claude", "s-1", true);
  assert.equal(isSessionMutedInPrefs({ enabled: true, keepAlive: false, promptDismissed: false, sawApproval: false, kinds: {}, mutedSessions: { d1: list }, pendingUnregister: [] }, "d1", "claudeCode", "s-1"), true);
  list = toggleMutedSession(list, "claudeCode", "s-1", false);
  assert.deepEqual(list, []);

  let full = [];
  for (let i = 0; i < MAX_MUTED_SESSIONS + 15; i += 1) {
    full = toggleMutedSession(full, "codex", `s-${i}`, true);
  }
  assert.equal(full.length, MAX_MUTED_SESSIONS);
  assert.equal(full[0].sessionId, "s-15");

  const rig = makeRig();
  await rig.controller.start();
  await settle();
  await rig.controller.setSessionMuted("desk-aaaaaa", { provider: "claudeCode", sessionId: "s-run" }, true);
  assert.equal(rig.controller.isSessionMuted("desk-aaaaaa", "claude", "s-run"), true);
  assert.deepEqual(rig.calls("push.setPrefs").at(-1).params, {
    kinds: ["approval", "attention", "done", "error"],
    mutedSessions: [{ provider: "claudeCode", sessionId: "s-run" }],
    live: { enabled: true, level: "basic", supported: true },
    prefsVersion: 2,
  });
  await rig.controller.clearMutedSessions("desk-aaaaaa");
  assert.equal(rig.controller.isSessionMuted("desk-aaaaaa", "claudeCode", "s-run"), false);
  assert.deepEqual(rig.calls("push.setPrefs").at(-1).params.mutedSessions, []);

  const oldRig = makeRig({ oldDesktop: true });
  await oldRig.controller.start();
  await settle();
  await oldRig.controller.setSessionMuted("desk-aaaaaa", { provider: "codex", sessionId: "s-old" }, true);
  assert.equal(oldRig.controller.isSessionMuted("desk-aaaaaa", "codex", "s-old"), true);

  const demoRig = makeRig({ demo: true, stored: { version: 2, enabled: true } });
  await demoRig.controller.start();
  await demoRig.controller.setSessionMuted("desk-aaaaaa", { provider: "codex", sessionId: "s-demo" }, true);
  assert.equal(demoRig.writes.length, 0);
});

test("viewing presence reports active session, avoids stale clear races, and governs foreground banners and cleanup", async () => {
  const rig = makeRig();
  rig.state.presented = [
    { id: "n-session-1", data: { body: { desktopId: "desk-aaaaaa", screen: "session", provider: "claude", sessionId: "s-1" } } },
    { id: "n-session-2", data: { body: { desktopId: "desk-aaaaaa", screen: "session", provider: "codex", sessionId: "s-2" } } },
  ];
  await rig.controller.start();
  await settle();

  const targetA = { desktopId: "desk-aaaaaa", provider: "claudeCode", sessionId: "s-1" };
  const targetB = { desktopId: "desk-aaaaaa", provider: "codex", sessionId: "s-2" };
  rig.controller.setViewing(targetA);
  await settle();
  assert.deepEqual(rig.calls("push.presence").at(-1).params, { foreground: true, viewing: { provider: "claudeCode", sessionId: "s-1" } });
  assert.deepEqual(rig.calls("dismiss").at(-1).ids, ["n-session-1"]);

  rig.controller.setViewing(targetB);
  rig.controller.clearViewing(targetA);
  assert.equal(sameViewingTarget(rig.controller.currentViewing(), targetB), true);

  rig.controller.clearViewing(targetB);
  await settle();
  assert.equal(rig.controller.currentViewing(), null);
  assert.deepEqual(rig.calls("push.presence").at(-1).params, { foreground: true, viewing: null });

  const sameBanner = decideForegroundPresentation({ body: { desktopId: "desk-aaaaaa", screen: "session", provider: "claude", sessionId: "s-1" } }, targetA);
  assert.equal(sameBanner.shouldShowBanner, false);
  const otherBanner = decideForegroundPresentation({ body: { desktopId: "desk-aaaaaa", screen: "session", provider: "codex", sessionId: "s-2" } }, targetA);
  assert.equal(otherBanner.shouldShowBanner, true);
  const homeBanner = decideForegroundPresentation({ body: { desktopId: "desk-aaaaaa", screen: "session", provider: "codex", sessionId: "s-2" } }, null);
  assert.equal(homeBanner.shouldShowBanner, false);

  const cleaned = planCleanup(rig.state.presented, { known: { "desk-aaaaaa": [] }, paired: ["desk-aaaaaa"] }, false, targetA);
  assert.deepEqual(cleaned.dismiss, ["n-session-1"]);
});

test("Q-61: keepAlive local notifications still deliver approvals for muted sessions while respecting the approval category switch", async () => {
  const rig = makeRig({ keepAlive: true, stored: { keepAlive: true, mutedSessions: { "desk-aaaaaa": [{ provider: "claudeCode", sessionId: "s-muted" }] } } });
  await rig.controller.start();
  await settle();
  rig.state.app = "background";
  rig.state.pending["desk-aaaaaa"] = [
    { id: 1, agent: "claude", sessionId: "s-muted", toolName: "Bash" },
    { id: 2, agent: "codex", sessionId: "s-open", toolName: "Edit" },
  ];
  rig.events.get("desk-aaaaaa:approvals.arrived")();
  await settle();
  assert.deepEqual(rig.calls("local").map((item) => item.notice.data.approvalId), ["1", "2"]);
});

test("fake-desktop push simulator reflects switches, mute (without suppressing approval), viewing suppression, and fixed server copy", () => {
  const fake = createFakePush({ failing: new Map() });
  fake.register("phone-1", { platform: "apns", environment: "sandbox", language: "zh", kinds: ["approval", "attention", "done", "error"], mutedSessions: [], prefsVersion: 2 });
  fake.presence("phone-1", { foreground: false });
  const delivered = fake.simulateEvent(buildFakePushEvent("attention", "Fake Mac", "codex", "s-ask"));
  assert.equal(delivered[0].outcome, "delivered");
  assert.deepEqual(delivered[0].serverView.aps.alert, { "title-loc-key": "fuyu.push.title", "loc-key": "fuyu.push.body" });

  fake.setPrefs("phone-1", { kinds: ["approval", "error"], mutedSessions: [{ provider: "codex", sessionId: "s-ask" }], prefsVersion: 2 });
  assert.equal(fake.simulateEvent(buildFakePushEvent("attention", "Fake Mac", "codex", "s-ask"))[0].outcome, "skipped:kind-disabled(attention)");
  assert.equal(fake.simulateEvent(buildFakePushEvent("error", "Fake Mac", "codex", "s-ask"))[0].outcome, "skipped:session-muted");
  assert.equal(fake.simulateEvent(buildFakePushEvent("approval", "Fake Mac", "codex", "s-ask"))[0].outcome, "delivered");

  fake.setPrefs("phone-1", { kinds: ["approval", "attention", "done", "error"], mutedSessions: [], prefsVersion: 2 });
  fake.presence("phone-1", { foreground: true, viewing: { provider: "codex", sessionId: "s-ask" } });
  assert.equal(fake.simulateEvent(buildFakePushEvent("attention", "Fake Mac", "codex", "s-ask"))[0].outcome, "skipped:viewing-session");
  assert.equal(fake.simulateEvent(buildFakePushEvent("done", "Fake Mac", "opencode", "s-done"))[0].outcome, "delivered");
});
