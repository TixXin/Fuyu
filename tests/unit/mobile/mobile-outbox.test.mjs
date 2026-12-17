import assert from "node:assert/strict";
import { test } from "node:test";
import { createIdentity, DesktopGateway, encodePairing } from "../../../packages/mobile-client/src/index.mjs";
import { startDirectServer } from "../../../packages/mobile-client/src/node/index.mjs";
import { createSendOnce } from "../../../plugins/v3/official/mobile-bridge/src/sendOnce.ts";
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

async function rig(t) {
  const identity = await createIdentity();
  const desktop = { id: "desk-outbox-001", name: "Outbox Mac" };
  const executed = [];
  const sendOnce = createSendOnce();
  const gateway = new DesktopGateway({
    identity,
    desktop,
    handlers: {
      "desktop.about": () => ({ name: desktop.name, protocol: 1, methods: [] }),
      "control.sendPrompt": (params, { deviceId }) =>
        sendOnce(deviceId, params.clientId, async () => {
          executed.push(params.text);
          if (params.text.startsWith("slow")) await sleep(400);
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
  return { phone, executed, desktopId: desktop.id };
}

function outboxFor(phone, saved = [], busy) {
  let next = 0;
  const outbox = new Outbox({
    sender: (desktopId) => {
      const client = phone.rpcFor(desktopId);
      return client ? (params) => client.request("control.sendPrompt", params) : null;
    },
    save: (entries) => saved.splice(0, saved.length, ...structuredClone(entries)),
    newId: () => `msg-${++next}-${Math.random().toString(16).slice(2, 8)}`,
    busy,
  });
  const stop = phone.subscribe(() => {
    if (phone.rpc) void outbox.flush();
  });
  return Object.assign(outbox, { stop });
}

async function goOffline(phone) {
  phone.setActive(false);
  phone.rpc.link.ws.close();
  await waitFor(() => phone.snapshot().state === "offline");
}

const DESK = "desk-outbox-001";
const A = { provider: "claudeCode", sessionId: "s1" };
const B = { provider: "codex", sessionId: "s2" };
const refOf = (session) => ({ desktopId: DESK, ...session });

test("messages sent while offline wait in the queue and go out in order once the phone reconnects", async (t) => {
  const { phone, executed } = await rig(t);
  const outbox = outboxFor(phone);
  await goOffline(phone);

  await outbox.submit(refOf(A), { ...A, text: "first" });
  await outbox.submit(refOf(A), { ...A, text: "second" });
  await outbox.submit(refOf(B), { ...B, text: "other session" });
  assert.deepEqual(executed, [], "nothing reaches the desktop while offline");
  assert.deepEqual(outbox.entries().map((entry) => [entry.params.text, entry.state]), [["first", "queued"], ["second", "queued"], ["other session", "queued"]]);

  const dropped = await outbox.submit(refOf(A), { ...A, text: "never mind" });
  assert.equal(outbox.cancel(dropped.id), true, "a waiting message can be cancelled");

  phone.setActive(true);
  await waitFor(() => outbox.entries().length === 0);
  assert.deepEqual(executed, ["first", "second", "other session"]);
});

test("a message whose reply was lost to a dropped link is resent with the same id and runs only once", async (t) => {
  const { phone, executed } = await rig(t);
  const outbox = outboxFor(phone);

  const pending = outbox.submit(refOf(A), { ...A, text: "slow job" });
  await waitFor(() => executed.length === 1);
  phone.rpc.link.ws.close();
  await pending;
  await waitFor(() => outbox.entries().length === 0, 8000);
  assert.deepEqual(executed, ["slow job"], "the resend after reconnecting did not run the prompt again");

  const clientId = "same-id-0001";
  const first = await phone.rpc.request("control.sendPrompt", { ...A, text: "twice", clientId });
  const second = await phone.rpc.request("control.sendPrompt", { ...A, text: "twice", clientId });
  assert.deepEqual([first.accepted, second.accepted], [true, true]);
  assert.deepEqual(executed, ["slow job", "twice"]);
  await phone.rpc.request("control.sendPrompt", { ...A, text: "old phone" });
  await phone.rpc.request("control.sendPrompt", { ...A, text: "old phone" });
  assert.deepEqual(executed.slice(2), ["old phone", "old phone"], "without an id every request runs, as before");
});

test("after the app restarts, unsent messages wait for a tap instead of going out on their own", async (t) => {
  const { phone, executed } = await rig(t);
  const saved = [];
  const before = outboxFor(phone, saved);
  await goOffline(phone);
  await before.submit(refOf(A), { ...A, text: "from yesterday" });
  await before.submit(refOf(A), { ...A, text: "also old" });
  assert.equal(saved.length, 2, "queued messages are written down");
  before.stop();

  const after = outboxFor(phone);
  after.restore(structuredClone(saved));
  phone.setActive(true);
  await waitFor(() => phone.snapshot().state === "online");
  await after.flush();
  await sleep(100);
  assert.deepEqual(executed, [], "restored messages are not sent without the user");
  assert.deepEqual(after.entries().map((entry) => entry.state), ["held", "held"]);

  await after.submit(refOf(A), { ...A, text: "new" });
  assert.deepEqual(executed, [], "a new message in the same session stays behind the held ones");

  await after.confirm(after.entries()[0].id);
  assert.deepEqual(executed, ["from yesterday"]);
  assert.equal(after.cancel(after.entries()[0].id), true);
  await waitFor(() => after.entries().length === 0);
  assert.deepEqual(executed, ["from yesterday", "new"]);
});

test("a message sent while the agent is still working waits for the turn to end, without holding up other sessions", async (t) => {
  const { phone, executed } = await rig(t);
  const working = new Set(["claudeCode:s1"]);
  const outbox = outboxFor(phone, [], (desktopId, provider, sessionId) => working.has(`${provider}:${sessionId}`));

  await outbox.submit(refOf(A), { ...A, text: "after this turn" });
  await outbox.submit(refOf(B), { ...B, text: "other session" });
  await waitFor(() => executed.length === 1);
  await sleep(50);
  assert.deepEqual(executed, ["other session"]);
  assert.equal(outbox.waitsForTurn(refOf(A)), true);
  assert.deepEqual(outbox.entries().map((entry) => [entry.params.text, entry.state]), [["after this turn", "queued"]]);

  working.clear();
  await outbox.flush();
  await waitFor(() => outbox.entries().length === 0);
  assert.deepEqual(executed, ["other session", "after this turn"]);
});

test("Q-88: a slow request to one computer does not block sending to another computer", async () => {
  let releaseSlow;
  const slowDone = new Promise((resolve) => {
    releaseSlow = resolve;
  });
  const delivered = [];
  let seq = 0;

  const outbox = new Outbox({
    sender: (desktopId) => async (params) => {
      if (desktopId === "desk-slow") {
        await slowDone;
        delivered.push(`slow:${params.text}`);
        return { accepted: true };
      }
      delivered.push(`fast:${params.text}`);
      return { accepted: true };
    },
    save: () => undefined,
    newId: () => `q88-${++seq}`,
  });

  const slowSubmit = outbox.submit({ desktopId: "desk-slow", ...A }, { ...A, text: "heavy" });
  const slowSecond = outbox.submit({ desktopId: "desk-slow", ...A }, { ...A, text: "after-heavy" });
  await waitFor(() => outbox.entries().some((entry) => entry.desktopId === "desk-slow" && entry.state === "sending"));

  const fastFinished = await Promise.race([
    outbox.submit({ desktopId: "desk-fast", ...B }, { ...B, text: "urgent" }).then(() => true),
    sleep(300).then(() => false),
  ]);
  assert.equal(fastFinished, true, "fast computer submit must not wait behind slow computer");
  assert.deepEqual(delivered, ["fast:urgent"]);

  releaseSlow();
  await Promise.all([slowSubmit, slowSecond]);
  assert.deepEqual(delivered, ["fast:urgent", "slow:heavy", "slow:after-heavy"]);
  assert.equal(outbox.entries().length, 0);
});
