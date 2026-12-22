import assert from "node:assert/strict";
import { test } from "node:test";
import "./phoneRuntime.mjs";

const { createPushController } = await import("../../../src/mobile/src/push/controller.ts");
const { createPrefsStore } = await import("../../../src/mobile/src/push/prefs.ts");

const tick = () => new Promise((resolve) => setImmediate(resolve));
async function settle() {
  for (let index = 0; index < 20; index += 1) await tick();
}

function rig({ stored = {}, permission = "granted", token = "tok-abcdefgh-1234", keepAlive = false, platform = "apns", slowService = false, applyHideBody } = {}) {
  const log = [];
  const later = [];
  const listeners = new Set();
  const appListeners = new Set();
  const state = { app: "active", permission, token, pending: { "desk-aaaaaa": [], "desk-bbbbbb": [] }, presented: [], tokenListener: null, failRegister: new Set(), noGateway: new Set(), running: false };
  const computers = [
    { id: "desk-aaaaaa", state: "online", epoch: 1, name: "Studio" },
    { id: "desk-bbbbbb", state: "online", epoch: 1, name: "Laptop" },
  ];
  const events = new Map();
  const rpcFor = (id) => {
    const computer = computers.find((item) => item.id === id);
    if (!computer || computer.state !== "online") return null;
    return {
      request: async (method, params = {}) => {
        log.push({ id, method, params });
        if (method === "push.register") {
          if (state.noGateway.has(id)) return { registered: false, reason: "NO_GATEWAY" };
          if (state.failRegister.has(id)) throw Object.assign(new Error("x"), { code: "GATEWAY_REJECTED" });
          return { registered: true, expiresAt: Date.now() + 86_400_000 * 30 };
        }
        if (method === "approvals.list") return { approvals: state.pending[id].map((approvalId) => ({ id: approvalId, agent: "claude", sessionId: "s1", toolName: "Bash" })) };
        return {};
      },
      on: (event, listener) => {
        const key = `${id}:${event}`;
        events.set(key, listener);
        return () => events.delete(key);
      },
    };
  };
  const writes = [];
  const prefs = createPrefsStore({ read: async () => stored, write: async (value) => void writes.push(value) });
  const system = {
    platform,
    environment: "sandbox",
    language: () => "zh",
    permission: async () => state.permission,
    request: async () => {
      log.push({ method: "system.request" });
      state.permission = "granted";
      return "granted";
    },
    token: async () => state.token,
    onToken: (listener) => {
      state.tokenListener = listener;
      return () => undefined;
    },
    presented: async () => state.presented,
    dismiss: async (ids) => void log.push({ method: "dismiss", ids }),
    dismissAll: async () => void log.push({ method: "dismissAll" }),
    setBadge: async (count) => void log.push({ method: "badge", count }),
    showLocal: async (notice) => void log.push({ method: "local", notice }),
    openSettings: async () => undefined,
  };
  const native = keepAlive ? { start: () => void ((state.running = !slowService), log.push({ method: "keepAlive.start" })), stop: () => void ((state.running = false), log.push({ method: "keepAlive.stop" })), running: () => state.running } : null;
  const controller = createPushController({
    connection: {
      subscribe: (listener) => (listeners.add(listener), () => listeners.delete(listener)),
      computers: () => computers.map((item) => ({ ...item })),
      rpcFor,
    },
    system,
    prefs,
    keepAlive: native,
    app: { state: () => state.app, subscribe: (listener) => (appListeners.add(listener), () => appListeners.delete(listener)) },
    now: () => Date.now(),
    schedule: (run, ms) => (later.push({ run, ms }), () => undefined),
    applyHideBody,
    localText: (language, computer, item) => ({ title: `${computer} 等你`, body: item.toolName }),
  });
  const changed = () => {
    for (const listener of listeners) listener();
  };
  const setApp = async (next) => {
    state.app = next;
    for (const listener of appListeners) listener(next);
    await settle();
  };
  const calls = (method) => log.filter((item) => item.method === method);
  return { controller, prefs, log, state, computers, changed, setApp, calls, events, writes, later };
}

const enabledPrefs = { enabled: true };

test("hiding notification content is only kept once the extensions have it", async () => {
  let works = true;
  const { controller, prefs } = rig({ applyHideBody: async () => ({ ok: works, hidden: true }) });
  await controller.start();
  assert.equal(await controller.setHideBody(true), true);
  assert.equal(prefs.get().hideBody, true);
  works = false;
  assert.equal(await controller.setHideBody(false), false);
  assert.equal(prefs.get().hideBody, true);
  const old = rig();
  await old.controller.start();
  assert.equal(await old.controller.setHideBody(true), false);
  assert.equal(old.prefs.get().hideBody, false);
});

test("with alerts on, connecting registers the computer once with the system token and tells it the app is in front", async () => {
  const { controller, calls, computers, changed } = rig({ stored: enabledPrefs });
  computers[1].state = "offline";
  await controller.start();
  await settle();
  const register = calls("push.register");
  assert.equal(register.length, 1);
  assert.deepEqual(register[0], {
    id: "desk-aaaaaa",
    method: "push.register",
    params: { platform: "apns", token: "tok-abcdefgh-1234", environment: "sandbox", language: "zh", kinds: ["approval", "attention", "done", "error"], mutedSessions: [], live: { enabled: true, level: "basic", supported: true }, prefsVersion: 2 },
  });
  assert.deepEqual(calls("push.presence").map((item) => [item.id, item.params.foreground]), [["desk-aaaaaa", true]]);
  assert.equal(controller.getState().statuses["desk-aaaaaa"].state, "registered");
  assert.equal(controller.getState().statuses["desk-bbbbbb"].state, "offline");
  computers[1].state = "online";
  computers[1].epoch = 2;
  changed();
  await settle();
  assert.deepEqual(calls("push.register").map((item) => item.id), ["desk-aaaaaa", "desk-bbbbbb"]);
  computers[0].epoch = 2;
  changed();
  await settle();
  assert.deepEqual(calls("push.register").map((item) => item.id), ["desk-aaaaaa", "desk-bbbbbb", "desk-aaaaaa"]);
});

test("going to the background and coming back reports presence to every online computer", async () => {
  const { controller, calls, setApp } = rig({ stored: enabledPrefs });
  await controller.start();
  await settle();
  const before = calls("push.presence").length;
  await setApp("inactive");
  assert.equal(calls("push.presence").length, before);
  await setApp("background");
  assert.deepEqual(calls("push.presence").slice(before).map((item) => [item.id, item.params.foreground]), [["desk-aaaaaa", false], ["desk-bbbbbb", false]]);
  await setApp("active");
  assert.deepEqual(calls("push.presence").slice(before + 2).map((item) => [item.id, item.params.foreground]), [["desk-aaaaaa", true], ["desk-bbbbbb", true]]);
});

test("nothing is registered or reported before the user turns alerts on, and the system asks only when they do", async () => {
  const { controller, calls, state } = rig({ permission: "undetermined" });
  await controller.start();
  await settle();
  assert.equal(calls("push.register").length + calls("push.presence").length + calls("system.request").length, 0);
  assert.equal(controller.getState().permission, "undetermined");
  assert.equal(await controller.enable(), "ok");
  await settle();
  assert.equal(calls("system.request").length, 1);
  assert.equal(calls("push.register").length, 2);
  assert.equal(controller.getState().prefs.enabled, true);
  assert.equal(state.permission, "granted");
});

test("a refused permission leaves alerts off, and a permission taken away later turns them off at start", async () => {
  const denied = rig({ permission: "denied" });
  await denied.controller.start();
  assert.equal(await denied.controller.enable(), "denied");
  assert.equal(denied.controller.getState().prefs.enabled, false);
  assert.equal(denied.calls("push.register").length, 0);
  const revoked = rig({ stored: enabledPrefs, permission: "denied" });
  await revoked.controller.start();
  await settle();
  assert.equal(revoked.controller.getState().prefs.enabled, false);
  assert.equal(revoked.calls("push.register").length, 0);
});

test("a phone with no system token says so and registers nothing", async () => {
  const { controller, calls } = rig({ stored: enabledPrefs, token: null, platform: "fcm" });
  await controller.start();
  await settle();
  assert.equal(controller.getState().token, "none");
  assert.equal(calls("push.register").length, 0);
});

test("a new token or a changed switch registers again, and one computer refusing does not affect the other", async () => {
  const { controller, calls, state } = rig({ stored: enabledPrefs });
  state.failRegister.add("desk-bbbbbb");
  await controller.start();
  await settle();
  assert.equal(controller.getState().statuses["desk-aaaaaa"].state, "registered");
  assert.equal(controller.getState().statuses["desk-bbbbbb"].state, "rejected");
  state.tokenListener("tok-rotated-5678");
  await settle();
  assert.deepEqual(calls("push.register").slice(-2).map((item) => item.params.token), ["tok-rotated-5678", "tok-rotated-5678"]);
  await controller.setKind("desk-aaaaaa", "done", false);
  assert.deepEqual(calls("push.register").at(-1).params.kinds, ["approval", "attention", "error"]);
  assert.deepEqual(controller.getState().prefs.kinds["desk-aaaaaa"], { approval: true, attention: true, done: false, error: true });
});

test("turning alerts off unregisters online computers and the offline ones the next time they connect", async () => {
  const { controller, calls, computers, changed } = rig({ stored: enabledPrefs });
  await controller.start();
  await settle();
  computers[1].state = "offline";
  changed();
  await controller.disable();
  assert.deepEqual(calls("push.unregister").map((item) => item.id), ["desk-aaaaaa"]);
  assert.deepEqual(controller.getState().prefs.pendingUnregister, ["desk-bbbbbb"]);
  assert.equal(controller.getState().prefs.enabled, false);
  computers[1].state = "online";
  computers[1].epoch = 5;
  changed();
  await settle();
  assert.deepEqual(calls("push.unregister").map((item) => item.id), ["desk-aaaaaa", "desk-bbbbbb"]);
  assert.deepEqual(controller.getState().prefs.pendingUnregister, []);
  assert.equal(calls("push.register").length, 2);
});

test("a computer that is unpaired drops its registration state and its pending approvals", async () => {
  const { controller, computers, changed } = rig({ stored: enabledPrefs });
  await controller.start();
  await settle();
  assert.equal(controller.getState().statuses["desk-aaaaaa"].state, "registered");
  computers.splice(0, 1);
  changed();
  assert.equal(controller.getState().statuses["desk-aaaaaa"], undefined);
  assert.equal(controller.getState().statuses["desk-bbbbbb"].state, "registered");
});

test("the first approval seen sets up the prompt, and opening the app clears handled notifications and sets the badge", async () => {
  const { controller, calls, state, events } = rig();
  state.pending["desk-aaaaaa"] = [4, 5];
  state.presented = [
    { id: "n1", data: { body: { desktopId: "desk-aaaaaa", screen: "approval", approvalId: "3" } } },
    { id: "n2", data: { body: { desktopId: "desk-aaaaaa", screen: "approval", approvalId: "4" } } },
  ];
  await controller.start();
  await settle();
  assert.equal(controller.getState().prefs.sawApproval, true);
  assert.equal(controller.getState().prefs.enabled, false);
  assert.equal(calls("badge").length, 0);
  await controller.enable();
  await settle();
  assert.deepEqual(calls("dismiss").at(-1).ids, ["n1"]);
  assert.equal(calls("badge").at(-1).count, 2);
  state.pending["desk-aaaaaa"] = [];
  events.get("desk-aaaaaa:approvals.closed")();
  await settle();
  assert.equal(calls("badge").at(-1).count, 0);
});

test("with keep connected on, the service follows the pairing and an approval arriving in the background raises a local notification", async () => {
  const { controller, calls, state, setApp, events, computers, changed } = rig({ stored: { keepAlive: true }, keepAlive: true });
  await controller.start();
  await settle();
  assert.equal(calls("keepAlive.start").length, 1);
  await setApp("background");
  state.pending["desk-aaaaaa"] = [9];
  events.get("desk-aaaaaa:approvals.arrived")();
  await settle();
  assert.deepEqual(calls("local").map((item) => item.notice), [{ title: "Studio 等你", body: "Bash", data: { desktopId: "desk-aaaaaa", screen: "approval", approvalId: "9", provider: "claude", sessionId: "s1" } }]);
  events.get("desk-aaaaaa:approvals.arrived")();
  await settle();
  assert.equal(calls("local").length, 1);
  computers.length = 0;
  changed();
  assert.equal(calls("keepAlive.stop").length, 1);
  assert.equal(controller.getState().keepAliveRunning, false);
  assert.equal(await controller.setKeepAlive(false), "ok");
  assert.equal(controller.getState().prefs.keepAlive, false);
});

test("turning keep connected on takes a baseline, so the very next approval in the background notifies", async () => {
  const { controller, calls, state, setApp, events } = rig({ stored: { sawApproval: true }, keepAlive: true });
  await controller.start();
  await settle();
  assert.equal(calls("approvals.list").length, 0);
  assert.equal(await controller.setKeepAlive(true), "ok");
  await settle();
  await setApp("background");
  state.pending["desk-aaaaaa"] = [3];
  events.get("desk-aaaaaa:approvals.arrived")();
  await settle();
  assert.deepEqual(calls("local").map((item) => item.notice.data.approvalId), ["3"]);
});

test("the running note follows a service that only comes up after the start call returned", async () => {
  const { controller, state, later } = rig({ keepAlive: true, slowService: true });
  await controller.start();
  await controller.setKeepAlive(true);
  assert.equal(controller.getState().keepAliveRunning, false);
  state.running = true;
  for (const item of later.filter((entry) => entry.ms <= 1000)) item.run();
  assert.equal(controller.getState().keepAliveRunning, true);
});

test("a tapped link still gets the pending list when another refresh starts meanwhile", async () => {
  const { controller, state, events } = rig({ stored: enabledPrefs });
  await controller.start();
  await settle();
  state.pending["desk-aaaaaa"] = [4];
  const asked = controller.fetchPending("desk-aaaaaa");
  events.get("desk-aaaaaa:approvals.arrived")();
  assert.deepEqual(await asked, [4]);
});

test("keep connected is not offered without the native service", async () => {
  const { controller } = rig();
  await controller.start();
  assert.equal(controller.getState().keepAliveAvailable, false);
  assert.equal(await controller.setKeepAlive(true), "unavailable");
});

test("no-gateway computers retry when returning to foreground or refreshing notification statuses", async () => {
  const { controller, state, setApp } = rig({ stored: enabledPrefs });
  state.noGateway.add("desk-aaaaaa");
  state.noGateway.add("desk-bbbbbb");
  await controller.start();
  await settle();
  assert.equal(controller.getState().statuses["desk-aaaaaa"].state, "no-gateway");
  assert.equal(controller.getState().statuses["desk-bbbbbb"].state, "no-gateway");

  state.noGateway.delete("desk-aaaaaa");
  await setApp("active");
  assert.equal(controller.getState().statuses["desk-aaaaaa"].state, "registered");
  assert.equal(controller.getState().statuses["desk-bbbbbb"].state, "no-gateway");

  state.noGateway.delete("desk-bbbbbb");
  await controller.refreshStatuses();
  await settle();
  assert.equal(controller.getState().statuses["desk-bbbbbb"].state, "registered");
});

test("stored alert settings survive damage and default to everything on for a new computer", async () => {
  const { readPrefs, switchesOf, kindsOf } = await import("../../../src/mobile/src/push/prefs.ts");
  assert.deepEqual(readPrefs(null), { version: 2, enabled: true, asked: false, keepAlive: true, hideBody: false, promptDismissed: false, sawApproval: false, kinds: {}, mutedSessions: {}, live: {}, pendingUnregister: [] });
  const prefs = readPrefs({ enabled: true, kinds: { x: { done: false }, y: "junk" }, mutedSessions: { x: [{ provider: "claudeCode", sessionId: "s-1" }, { provider: "../bad", sessionId: "s-2" }] }, pendingUnregister: ["k", 3] });
  assert.deepEqual(prefs.kinds.x, { approval: true, attention: true, done: false, error: true });
  assert.deepEqual(prefs.mutedSessions.x, [{ provider: "claudeCode", sessionId: "s-1" }]);
  assert.deepEqual(prefs.pendingUnregister, ["k"]);
  assert.deepEqual(kindsOf(prefs, "x"), ["approval", "attention", "error"]);
  assert.deepEqual(switchesOf(prefs, "unknown"), { approval: true, attention: true, done: true, error: true });
});

test("a fresh install waits for the user's first allow: it neither asks the system nor registers on its own", async () => {
  const { controller, calls, prefs } = rig({ stored: null, permission: "undetermined" });
  await controller.start();
  await settle();
  assert.equal(prefs.get().enabled, true);
  assert.equal(calls("system.request").length, 0);
  assert.equal(calls("push.register").length, 0);
  const { notificationsActive } = await import("../../../src/mobile/src/push/notifyState.ts");
  assert.equal(notificationsActive(prefs.get(), controller.getState().permission), false);
  assert.equal(prefs.get().asked, false);
  assert.equal(await controller.enable(), "ok");
  await settle();
  assert.equal(calls("system.request").length, 1);
  assert.equal(calls("push.register").length > 0, true);
});

test("a fresh install whose system permission was refused shows alerts off", async () => {
  const { controller, calls, prefs } = rig({ stored: null, permission: "denied" });
  await controller.start();
  await settle();
  assert.equal(prefs.get().enabled, false);
  assert.equal(calls("push.register").length, 0);
});

test("a fresh install whose system already grants notifications (older Android) still registers nothing until the user turns alerts on", async () => {
  const { controller, calls, prefs } = rig({ stored: null, permission: "granted" });
  await controller.start();
  await settle();
  assert.equal(calls("push.register").length, 0);
  assert.equal(calls("push.presence").length, 0);
  assert.equal(await controller.enable(), "ok");
  await settle();
  assert.equal(prefs.get().asked, true);
  assert.equal(calls("push.register").length > 0, true);
});
