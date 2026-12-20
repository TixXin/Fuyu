import assert from "node:assert/strict";
import { test } from "node:test";
import { createIdentity, DesktopGateway, encodePairing } from "../../../packages/mobile-client/src/index.mjs";
import { startDirectServer } from "../../../packages/mobile-client/src/node/index.mjs";
import { createSendOnce } from "../../../plugins/v3/official/mobile-bridge/src/sendOnce.ts";
import { LockStateTracker } from "../../../src/mobile/src/core/lockQueue.ts";
import { Outbox } from "../../../src/mobile/src/core/outbox.ts";
import { loadPhone, phoneNetwork, secureStore } from "./phoneRuntime.mjs";

const { Connection, resumeLog } = await loadPhone();

function sleep(ms) {
  return new Promise((resolve) => setTimeout(resolve, ms));
}

async function waitFor(check, timeoutMs = 5000) {
  const started = Date.now();
  while (!check()) {
    if (Date.now() - started > timeoutMs) throw new Error(`timed out after ${timeoutMs} ms`);
    await sleep(10);
  }
}

async function rig(t, { failFirst = null } = {}) {
  const identity = await createIdentity();
  const desktop = { id: "desk-lock-001", name: "Lock Mac" };
  const executed = [];
  let locked = true;
  let remainingFailure = failFirst;
  const sendOnce = createSendOnce();
  const gateway = new DesktopGateway({
    identity,
    desktop,
    handlers: {
      "desktop.about": () => ({ name: desktop.name, protocol: 1, methods: ["control.capabilities", "control.sendPrompt"] }),
      "control.capabilities": ({ sessionId }) =>
        sessionId === "l1-session"
          ? { controlTier: "L1", canSendPrompt: true, needsUnlock: false, channel: "claude-cli" }
          : { controlTier: "L2", canSendPrompt: true, needsUnlock: locked, bringsToFront: true, ...(locked ? { reasonCode: "SCREEN_LOCKED" } : {}) },
      "control.sendPrompt": (params, { deviceId }) =>
        sendOnce(deviceId, params.clientId, async () => {
          if (params.sessionId !== "l1-session" && locked) {
            return { accepted: false, errorCode: "SCREEN_LOCKED", message: "locked" };
          }
          if (remainingFailure) {
            const code = remainingFailure;
            remainingFailure = null;
            return { accepted: false, errorCode: code, message: `failed ${code}` };
          }
          executed.push(`${params.sessionId}:${params.text}`);
          return { accepted: true };
        }),
    },
  });
  const server = startDirectServer({ gateway, desktopId: desktop.id, host: "127.0.0.1" });
  const port = await server.ready;
  const { token, expiresAt } = gateway.createPairingToken();
  const code = encodePairing({ desktop: { id: desktop.id, publicKey: identity.publicKey, name: desktop.name }, endpoints: { lan: [`ws://127.0.0.1:${port}/ws`] }, token, expiresAt });

  secureStore.clear();
  resumeLog.clear();
  phoneNetwork.set("WIFI");
  const phone = new Connection();
  await phone.load();
  t.after(async () => {
    await phone.forget();
    await server.close();
  });
  assert.equal(await phone.pair(code), true, `pairing failed: ${phone.snapshot().error}`);
  return {
    phone,
    gateway,
    executed,
    desktopId: desktop.id,
    setLocked: (value) => {
      locked = value;
    },
  };
}

const DESK = "desk-lock-001";
const L2 = { desktopId: DESK, provider: "claudeCode", sessionId: "l2-session" };
const L1 = { desktopId: DESK, provider: "claudeCode", sessionId: "l1-session" };

test("messages queued while locked wait for unlock without blocking L1, then send in order once via desktop.lock", async (t) => {
  const { phone, gateway, executed, setLocked } = await rig(t);
  const tracker = new LockStateTracker();
  const saved = [];
  let seq = 0;
  const outbox = new Outbox({
    sender: (desktopId) => {
      const client = phone.rpcFor(desktopId);
      return client ? (params) => client.request("control.sendPrompt", params) : null;
    },
    save: (entries) => saved.splice(0, saved.length, ...structuredClone(entries)),
    newId: () => `lock-msg-${++seq}`,
    locked: (desktopId, provider, sessionId) => tracker.isLocked(desktopId, provider, sessionId),
  });

  tracker.markSession(DESK, L2.provider, L2.sessionId, true, true);
  const off = phone.rpc.on("desktop.lock", (data) => {
    const next = tracker.markDesktop(DESK, data?.locked === true);
    if (next.changed) outbox.notify();
    if (next.unlocked) void outbox.flush();
  });
  t.after(off);

  await outbox.submit(L2, { text: "first", allowForegroundFallback: true });
  const cancelled = await outbox.submit(L2, { text: "drop me", allowForegroundFallback: true });
  await outbox.submit(L2, { text: "second", allowForegroundFallback: true });
  await outbox.submit(L1, { text: "terminal now" });

  assert.deepEqual(executed, ["l1-session:terminal now"]);
  assert.equal(outbox.waitsForUnlock(L2), true);
  assert.equal(outbox.cancel(cancelled.id), true);
  assert.deepEqual(saved.map((entry) => entry.params.text), ["first", "second"]);

  setLocked(false);
  await gateway.emit("desktop.lock", { locked: false });
  await waitFor(() => outbox.entries().length === 0);
  assert.deepEqual(executed, ["l1-session:terminal now", "l2-session:first", "l2-session:second"]);

  await gateway.emit("desktop.lock", { locked: false });
  await sleep(50);
  assert.deepEqual(executed, ["l1-session:terminal now", "l2-session:first", "l2-session:second"]);
});

test("failures after unlock stay in queue for retry or deletion, and capabilities unlock works without desktop.lock", async (t) => {
  const { phone, executed, setLocked } = await rig(t, { failFirst: "INPUT_NOT_EMPTY" });
  const tracker = new LockStateTracker();
  let seq = 0;
  const outbox = new Outbox({
    sender: (desktopId) => {
      const client = phone.rpcFor(desktopId);
      return client ? (params) => client.request("control.sendPrompt", params) : null;
    },
    save: () => undefined,
    newId: () => `retry-msg-${++seq}`,
    locked: (desktopId, provider, sessionId) => tracker.isLocked(desktopId, provider, sessionId),
  });

  tracker.markSession(DESK, L2.provider, L2.sessionId, true, true);
  await outbox.submit(L2, { text: "needs clear box", allowForegroundFallback: true });
  await outbox.submit(L2, { text: "follows after", allowForegroundFallback: true });
  assert.deepEqual(executed, []);

  setLocked(false);
  const caps = await phone.rpc.request("control.capabilities", { provider: L2.provider, sessionId: L2.sessionId });
  assert.equal(caps.needsUnlock, false);
  const next = tracker.markSession(DESK, L2.provider, L2.sessionId, false, true);
  assert.equal(next.unlocked, true);
  await outbox.flush();

  assert.deepEqual(outbox.entries().map((entry) => [entry.params.text, entry.state, entry.problemCode ?? null]), [
    ["needs clear box", "failed", "INPUT_NOT_EMPTY"],
    ["follows after", "queued", null],
  ]);

  await outbox.retry(outbox.entries()[0].id);
  await waitFor(() => outbox.entries().length === 0);
  assert.deepEqual(executed, ["l2-session:needs clear box", "l2-session:follows after"]);
});

test("lock-queued messages survive app kill and reopen via existing outbox persistence", async (t) => {
  const { phone, executed, setLocked } = await rig(t);
  const tracker = new LockStateTracker();
  const saved = [];
  let seq = 0;
  const makeOutbox = () =>
    new Outbox({
      sender: (desktopId) => {
        const client = phone.rpcFor(desktopId);
        return client ? (params) => client.request("control.sendPrompt", params) : null;
      },
      save: (entries) => saved.splice(0, saved.length, ...structuredClone(entries)),
      newId: () => `persist-msg-${++seq}`,
      locked: (desktopId, provider, sessionId) => tracker.isLocked(desktopId, provider, sessionId),
    });

  const beforeKill = makeOutbox();
  tracker.markSession(DESK, L2.provider, L2.sessionId, true, true);
  await beforeKill.submit(L2, { text: "kept across kill", allowForegroundFallback: true });
  assert.equal(saved.length, 1);
  assert.equal(saved[0].params.text, "kept across kill");

  const afterReopen = makeOutbox();
  afterReopen.restore(structuredClone(saved));
  assert.deepEqual(afterReopen.entries().map((entry) => [entry.params.text, entry.state]), [["kept across kill", "held"]]);

  setLocked(false);
  tracker.markSession(DESK, L2.provider, L2.sessionId, false, true);
  await afterReopen.confirm(afterReopen.entries()[0].id);
  await waitFor(() => afterReopen.entries().length === 0);
  assert.deepEqual(executed, ["l2-session:kept across kill"]);
});
