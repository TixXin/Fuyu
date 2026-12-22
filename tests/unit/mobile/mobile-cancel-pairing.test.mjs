import assert from "node:assert/strict";
import { test } from "node:test";
import { createIdentity, DesktopGateway, encodePairing } from "../../../packages/mobile-client/src/index.mjs";
import { startDirectServer } from "../../../packages/mobile-client/src/node/index.mjs";
import { confirmCodes, loadPhone, secureStore } from "./phoneRuntime.mjs";

const { Connection, resumeLog } = await loadPhone();

function sleep(ms) {
  return new Promise((resolve) => setTimeout(resolve, ms));
}

async function waitFor(check, timeoutMs = 8000) {
  const started = Date.now();
  while (!check()) {
    if (Date.now() - started > timeoutMs) throw new Error(`timed out after ${timeoutMs} ms`);
    await sleep(10);
  }
}

async function desk(t, id, name, onPairRequest = null, onDevicesChanged = () => {}) {
  const identity = await createIdentity();
  const gateway = new DesktopGateway({
    identity,
    desktop: { id, name },
    handlers: {
      "desktop.about": () => ({ name, protocol: 1, methods: [] }),
      "device.unpair": (_params, ctx) => {
        ctx.afterReply(() => ctx.gateway.revoke(ctx.deviceId));
        return {};
      },
    },
    onPairRequest,
    onDevicesChanged,
  });
  const server = startDirectServer({ gateway, desktopId: id, host: "127.0.0.1" });
  const port = await server.ready;
  t.after(() => server.close());
  const endpoints = { lan: [`ws://127.0.0.1:${port}/ws`], tailscale: [], relay: null };
  const found = { desktop: { id, publicKey: identity.publicKey, name }, endpoints };
  const code = () => {
    const { token, expiresAt } = gateway.createPairingToken();
    return encodePairing({ desktop: found.desktop, endpoints, token, expiresAt });
  };
  return { gateway, found, code };
}

async function phoneWithFirst(t) {
  secureStore.clear();
  resumeLog.clear();
  const first = await desk(t, "desk-cancel-first", "First");
  const phone = new Connection();
  confirmCodes(phone);
  await phone.load();
  t.after(() => phone.forget());
  assert.equal(await phone.pair(first.code()), true);
  await waitFor(() => phone.snapshot().state === "online");
  return { phone, first };
}

function assertStillOnlyFirst(phone) {
  const snap = phone.snapshot();
  assert.deepEqual(snap.computers.map((item) => item.id), ["desk-cancel-first"]);
  assert.equal(snap.computers[0].state, "online");
  assert.equal(snap.pairing, false);
  assert.equal(snap.pairError, null);
}

test("cancelling a second computer while it waits for the answer leaves only the first computer", async (t) => {
  const { phone } = await phoneWithFirst(t);
  let asked = false;
  let aborted = false;
  const second = await desk(t, "desk-cancel-second", "Second", (request) => {
    asked = true;
    request.signal.addEventListener("abort", () => (aborted = true));
    return new Promise(() => {});
  });
  const pairing = phone.pairFound(second.found);
  await waitFor(() => asked);
  await waitFor(() => Boolean(phone.snapshot().checkCode));
  phone.cancelPairing();
  assert.equal(await pairing, false);
  await waitFor(() => aborted);
  assertStillOnlyFirst(phone);
  assert.deepEqual(second.gateway.listDevices(), []);
});

test("cancelling right before the first lookup finishes never starts a second pairing", async (t) => {
  const { phone } = await phoneWithFirst(t);
  let asked = 0;
  const second = await desk(t, "desk-cancel-second", "Second", () => {
    asked++;
    return true;
  });
  const stop = phone.subscribe(() => {
    if (phone.snapshot().pairing) phone.cancelPairing();
  });
  t.after(stop);
  const pairing = phone.pairFound(second.found);
  assert.equal(await pairing, false);
  await sleep(150);
  assert.equal(asked, 0);
  assertStillOnlyFirst(phone);
  assert.deepEqual(second.gateway.listDevices(), []);
});

for (const delay of [0, 1, 2]) {
  test(`cancelling ${delay} ms after the computer said yes still ends with one computer and nothing left on the second`, async (t) => {
    const { phone, first } = await phoneWithFirst(t);
    let answer;
    const second = await desk(t, "desk-cancel-second", "Second", () => new Promise((resolve) => (answer = resolve)));
    const pairing = phone.pairFound(second.found);
    await waitFor(() => answer);
    answer(true);
    if (delay) await sleep(delay);
    phone.cancelPairing();
    if (await pairing) {
      assert.equal(phone.snapshot().computers.length, 2, "a cancel that came after the pairing finished leaves a normal second computer");
      return;
    }
    assert.equal(phone.snapshot().pairError, null);
    await waitFor(() => second.gateway.listDevices().length === 0 && phone.snapshot().pendingUnpairIds.length === 0).catch((error) => {
      throw new Error(`${error.message}: devices ${second.gateway.listDevices().length}, pending ${phone.snapshot().pendingUnpairIds}`);
    });
    assertStillOnlyFirst(phone);
    assert.equal(first.gateway.listDevices().length, 1);
  });
}

test("a successful second pairing that nobody cancelled still works", async (t) => {
  const { phone } = await phoneWithFirst(t);
  const second = await desk(t, "desk-cancel-second", "Second", () => true);
  assert.equal(await phone.pairFound(second.found), true);
  assert.deepEqual(phone.snapshot().computers.map((item) => item.id).sort(), ["desk-cancel-first", "desk-cancel-second"]);
  assert.equal(second.gateway.listDevices().length, 1);
});

test("cancelling at the very moment the computer records the phone still removes it again", async (t) => {
  const { phone, first } = await phoneWithFirst(t);
  let recorded = 0;
  const second = await desk(t, "desk-cancel-second", "Second", () => true, (list) => {
    if (list.length === 1 && !recorded++) phone.cancelPairing();
  });
  assert.equal(await phone.pairFound(second.found), false);
  assert.equal(recorded > 0, true);
  await waitFor(() => second.gateway.listDevices().length === 0 && phone.snapshot().pendingUnpairIds.length === 0);
  assertStillOnlyFirst(phone);
  assert.equal(first.gateway.listDevices().length, 1);
});

test("cancelling a stalled pairing ends pairing state immediately and allows pairing another computer right away", async (t) => {
  secureStore.clear();
  resumeLog.clear();
  const phone = new Connection();
  confirmCodes(phone);
  await phone.load();
  t.after(() => phone.forget());
  const stalled = await desk(t, "desk-stalled", "Stalled", () => new Promise(() => {}));
  const fast = await desk(t, "desk-fast", "Fast");

  const firstAttempt = phone.pairFound(stalled.found);
  await waitFor(() => phone.snapshot().pairing && phone.snapshot().checkCode);
  phone.cancelPairing();

  assert.equal(phone.snapshot().pairing, false);
  assert.equal(phone.snapshot().checkCode, null);
  assert.equal(phone.snapshot().state, "idle");

  assert.equal(await phone.pair(fast.code()), true);
  assert.equal(await firstAttempt, false);
  assert.deepEqual(phone.snapshot().computers.map((item) => item.id), ["desk-fast"]);
  assert.equal(phone.snapshot().pairing, false);
});
