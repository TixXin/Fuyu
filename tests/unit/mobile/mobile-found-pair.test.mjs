import assert from "node:assert/strict";
import { test } from "node:test";
import { createIdentity, DesktopGateway } from "../../../packages/mobile-client/src/index.mjs";
import { startDirectServer } from "../../../packages/mobile-client/src/node/index.mjs";
import { confirmCodes, loadPhone, secureStore } from "./phoneRuntime.mjs";

const { Connection, resumeLog } = await loadPhone();
const RELAY = { url: "wss://relay.example.com/ws", room: "room-found-000001", accessCode: "letmein" };

async function waitFor(check, timeoutMs = 5000) {
  const started = Date.now();
  for (;;) {
    const value = check();
    if (value) return value;
    if (Date.now() - started > timeoutMs) throw new Error(`timed out after ${timeoutMs} ms`);
    await new Promise((resolve) => setTimeout(resolve, 10));
  }
}

async function foundDesktop(t, answer) {
  const identity = await createIdentity();
  const asked = [];
  const gateway = new DesktopGateway({
    identity,
    desktop: { id: "desk-found-0001", name: "Found Mac" },
    handlers: { "desktop.about": () => ({ name: "Found Mac", protocol: 1, methods: [] }) },
    welcome: () => ({ endpoints: { lan: [], tailscale: [], relay: RELAY } }),
    onPairRequest: (request) => {
      asked.push(request);
      return answer(request);
    },
  });
  const server = startDirectServer({ gateway, desktopId: "desk-found-0001", host: "127.0.0.1" });
  const port = await server.ready;
  t.after(() => server.close());
  const found = { desktop: { id: "desk-found-0001", publicKey: identity.publicKey, name: "Found Mac" }, endpoints: { lan: [`ws://127.0.0.1:${port}/ws`], tailscale: [], relay: null } };
  return { found, asked };
}

async function freshPhone(t, confirm = true) {
  secureStore.clear();
  resumeLog.clear();
  const phone = new Connection();
  if (confirm) confirmCodes(phone);
  await phone.load();
  t.after(() => phone.forget());
  return phone;
}

test("tapping Connect on a found computer shows the same check code as the computer, and once allowed the phone is paired with the relay it learned", async (t) => {
  let allow;
  const { found, asked } = await foundDesktop(t, () => new Promise((resolve) => (allow = resolve)));
  const phone = await freshPhone(t);
  const pairing = phone.pairFound(found);
  await waitFor(() => allow && phone.snapshot().checkCode, 10_000);
  assert.equal(phone.snapshot().state, "connecting");
  assert.equal(phone.snapshot().checkCode, asked[0].code);
  allow(true);
  assert.equal(await pairing, true, `pairing failed: ${phone.snapshot().error}`);
  const snap = phone.snapshot();
  assert.equal(snap.state, "online");
  assert.equal(snap.checkCode, null);
  assert.equal(snap.paired.desktop.name, "Found Mac");
  assert.deepEqual(snap.paired.endpoints.relay, RELAY, "the relay from the encrypted welcome is kept for when the phone leaves the Wi-Fi");
});

test("when the computer says no the phone shows that it was turned down and stays unpaired", async (t) => {
  const { found } = await foundDesktop(t, () => false);
  const phone = await freshPhone(t);
  assert.equal(await phone.pairFound(found), false);
  const snap = phone.snapshot();
  assert.equal(snap.error, "REJECTED");
  assert.equal(snap.paired, null);
  assert.equal(snap.checkCode, null);
  assert.equal(snap.state, "idle");
});

test("cancelling while the computer is asking returns at once without an error and withdraws the question", async (t) => {
  let asked = false;
  let aborted = false;
  const { found } = await foundDesktop(t, (request) => {
    asked = true;
    request.signal.addEventListener("abort", () => (aborted = true));
    return new Promise(() => {});
  });
  const phone = await freshPhone(t);
  const pairing = phone.pairFound(found);
  await waitFor(() => phone.snapshot().checkCode && asked, 10_000);
  const started = Date.now();
  phone.cancelPairing();
  assert.equal(await pairing, false);
  assert.ok(Date.now() - started < 2000);
  const snap = phone.snapshot();
  assert.equal(snap.error, null);
  assert.equal(snap.state, "idle");
  assert.equal(snap.checkCode, null);
  await waitFor(() => aborted, 10_000);
});

test("the phone keeps nothing until the person taps that the codes match, even after the computer allowed", async (t) => {
  const { found, asked } = await foundDesktop(t, () => true);
  const phone = await freshPhone(t, false);
  const pairing = phone.pairFound(found);
  await waitFor(() => phone.snapshot().codePending, 10_000);
  const code = phone.snapshot().checkCode;
  assert.match(code, /^\d{6}$/);
  await waitFor(() => asked.length === 1, 10_000);
  assert.equal(asked[0].code, code, "both sides show the same code");
  await new Promise((resolve) => setTimeout(resolve, 50));
  assert.equal(phone.snapshot().paired, null);
  assert.equal(phone.answerCheckCode(true), true);
  assert.equal(await pairing, true, `pairing failed: ${phone.snapshot().error}`);
  assert.equal(phone.snapshot().codePending, false);
  assert.equal(phone.snapshot().paired.desktop.id, "desk-found-0001");
});

test("tapping that the codes differ cancels the pairing on both sides", async (t) => {
  let aborted = false;
  const { found } = await foundDesktop(t, (request) => {
    request.signal.addEventListener("abort", () => (aborted = true));
    return new Promise(() => {});
  });
  const phone = await freshPhone(t, false);
  const pairing = phone.pairFound(found);
  await waitFor(() => phone.snapshot().codePending, 10_000);
  phone.answerCheckCode(false);
  assert.equal(await pairing, false);
  assert.equal(phone.snapshot().error, "PAIR_MISMATCH");
  assert.equal(phone.snapshot().paired, null);
  await waitFor(() => aborted, 10_000);
});

test("a computer with LAN pairing off sends the phone to the pairing code", async (t) => {
  const identity = await createIdentity();
  const gateway = new DesktopGateway({ identity, desktop: { id: "desk-found-0002", name: "Closed Mac" } });
  const server = startDirectServer({ gateway, desktopId: "desk-found-0002", host: "127.0.0.1" });
  const port = await server.ready;
  t.after(() => server.close());
  const phone = await freshPhone(t, false);
  assert.equal(await phone.pairFound({ desktop: { id: "desk-found-0002", publicKey: identity.publicKey, name: "Closed Mac" }, endpoints: { lan: [`ws://127.0.0.1:${port}/ws`], tailscale: [], relay: null } }), false);
  assert.equal(phone.snapshot().error, "PAIR_SCAN");
});
