import assert from "node:assert/strict";
import { test } from "node:test";
import { createIdentity, DesktopGateway, encodePairing, MobileClient } from "../../../packages/mobile-client/src/index.mjs";
import { startDirectServer } from "../../../packages/mobile-client/src/node/index.mjs";
import { unpairHandlers } from "../../../plugins/v3/official/mobile-bridge/src/unpairHandler.ts";
import { confirmCodes, loadPhone, phoneNetwork, secureStore } from "./phoneRuntime.mjs";

const { Connection, resumeLog } = await loadPhone();
const {
  classifyUnpairError,
  isPendingUnpairValid,
  parsePendingUnpairs,
  PENDING_UNPAIR_KEY,
} = await import("../../../src/mobile/src/core/pairStore.ts");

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

async function deskRig(t, id, name, { supportsUnpair = true, onPairRequest = null, onForgetPush = null } = {}) {
  const identity = await createIdentity();
  const desktop = { id, name };
  const forgottenPush = [];
  const notifier = {
    forget: async (device) => {
      if (device?.push) forgottenPush.push(device);
      await onForgetPush?.(device);
    },
  };
  const baseHandlers = {
    "desktop.about": () => ({ name, protocol: 1, methods: Object.keys(gateway.handlers).sort() }),
    echo: () => ({ from: name }),
    ...(supportsUnpair ? unpairHandlers(notifier) : {}),
  };
  const gateway = new DesktopGateway({ identity, desktop, handlers: baseHandlers, onPairRequest });
  let server = null;
  let port = 0;

  async function start() {
    if (server) return;
    server = startDirectServer({ gateway, desktopId: id, host: "127.0.0.1", port });
    port = await server.ready;
  }

  async function stop() {
    const current = server;
    server = null;
    if (current) await current.close();
  }

  await start();
  t.after(() => stop());

  const code = () => {
    const { token, expiresAt } = gateway.createPairingToken();
    return encodePairing({ desktop: { id, publicKey: identity.publicKey, name }, endpoints: { lan: [`ws://127.0.0.1:${port}/ws`] }, token, expiresAt });
  };

  const found = () => ({
    desktop: { id, publicKey: identity.publicKey, name },
    endpoints: { lan: [`ws://127.0.0.1:${port}/ws`], tailscale: [], relay: null },
  });

  return { id, name, identity, gateway, forgottenPush, code, found, start, stop, connections: () => server?.connections() ?? 0 };
}

async function freshPhone(t) {
  secureStore.clear();
  resumeLog.clear();
  phoneNetwork.set("WIFI");
  const phone = new Connection();
  confirmCodes(phone);
  await phone.load();
  t.after(async () => {
    phone.setActive(false);
    await phone.forget();
  });
  return phone;
}

test("pure unpair helpers classify errors and protect re-paired computers", () => {
  assert.equal(classifyUnpairError("NOT_PAIRED"), "done");
  assert.equal(classifyUnpairError("DENIED"), "done");
  assert.equal(classifyUnpairError("UNKNOWN_METHOD"), "unsupported");
  assert.equal(classifyUnpairError("TIMEOUT"), "retry");
  assert.equal(classifyUnpairError("NO_LINK"), "retry");

  const validEntry = { desktop: { id: "d1", publicKey: "pk1", name: "Mac" }, endpoints: { lan: [], tailscale: [], relay: null }, requestedAt: 100 };
  const parsed = parsePendingUnpairs([validEntry, { desktop: { id: "d1" } }, null, { ...validEntry, requestedAt: 200 }], new Set());
  assert.deepEqual(parsed, [validEntry]);
  assert.deepEqual(parsePendingUnpairs([validEntry], new Set(["d1"])), []);
  assert.equal(isPendingUnpairValid([validEntry], "d1", 100, new Set()), true);
  assert.equal(isPendingUnpairValid([validEntry], "d1", 100, new Set(["d1"])), false);
  assert.equal(isPendingUnpairValid([validEntry], "d1", 999, new Set()), false);
});

test("online unpair removes this phone on the computer, revokes its push registration, closes the link and requires confirmation to reconnect", async (t) => {
  let pairPrompts = 0;
  const mac = await deskRig(t, "desk-unpair-01", "Studio Mac", {
    onPairRequest: () => {
      pairPrompts += 1;
      return false;
    },
  });
  const phone = await freshPhone(t);
  assert.equal(await phone.pair(mac.code()), true);
  assert.equal(mac.gateway.listDevices().length, 1);
  const phoneId = mac.gateway.listDevices()[0].id;
  mac.gateway.patchDevice(phoneId, { push: { platform: "apns", environment: "production", language: "zh", kinds: ["approval"], grant: "g1", salt: "s1", gateway: "https://push.example", expiresAt: Date.now() + 60_000, registeredAt: Date.now() } });

  const outcome = await phone.forget(mac.id);
  assert.equal(outcome, "removed");
  assert.equal(phone.snapshot().computers.length, 0);
  assert.equal(phone.snapshot().pendingUnpairIds.length, 0);
  assert.equal(secureStore.has(PENDING_UNPAIR_KEY), false);
  await waitFor(() => mac.gateway.listDevices().length === 0 && mac.connections() === 0);
  assert.equal(mac.forgottenPush.length, 1);
  assert.equal(mac.forgottenPush[0].id, phoneId);

  const rejoined = await phone.pairFound(mac.found());
  assert.equal(rejoined, false);
  assert.equal(pairPrompts, 1);
});

test("offline unpair hides the computer immediately, stays hidden across restart and deletes on the computer once reachable", async (t) => {
  const mac = await deskRig(t, "desk-unpair-02", "Office Mac");
  const phone = await freshPhone(t);
  assert.equal(await phone.pair(mac.code()), true);
  await mac.stop();
  await waitFor(() => phone.snapshot().state === "offline");

  const outcome = await phone.forget(mac.id);
  assert.equal(outcome, "queued");
  assert.equal(phone.snapshot().computers.length, 0);
  assert.equal(phone.snapshot().paired, null);
  assert.deepEqual(phone.snapshot().pendingUnpairIds, [mac.id]);
  assert.equal(mac.gateway.listDevices().length, 1);
  phone.setActive(false);

  const restarted = new Connection();
  t.after(() => restarted.setActive(false));
  await restarted.load();
  assert.equal(restarted.snapshot().computers.length, 0);
  assert.equal(restarted.snapshot().paired, null);
  assert.deepEqual(restarted.snapshot().pendingUnpairIds, [mac.id]);

  await mac.start();
  await restarted.flushPendingUnpairs();
  await waitFor(() => mac.gateway.listDevices().length === 0 && restarted.snapshot().pendingUnpairIds.length === 0);
  assert.equal(restarted.snapshot().computers.length, 0);
  assert.equal(restarted.snapshot().paired, null);
  assert.equal(secureStore.has(PENDING_UNPAIR_KEY), false);
});

test("old desktop without device.unpair reports unsupported honestly and does not queue endless retries", async (t) => {
  const oldMac = await deskRig(t, "desk-unpair-03", "Old Mac", { supportsUnpair: false });
  const phone = await freshPhone(t);
  assert.equal(await phone.pair(oldMac.code()), true);

  const outcome = await phone.forget(oldMac.id);
  assert.equal(outcome, "unsupported");
  assert.equal(phone.snapshot().computers.length, 0);
  assert.equal(phone.snapshot().pendingUnpairIds.length, 0);
  assert.equal(oldMac.gateway.listDevices().length, 1);
});

test("re-pairing the same computer invalidates the old pending unpair so the new pairing stays intact", async (t) => {
  const mac = await deskRig(t, "desk-unpair-04", "Re-pair Mac");
  const phone = await freshPhone(t);
  assert.equal(await phone.pair(mac.code()), true);
  await mac.stop();
  await waitFor(() => phone.snapshot().state === "offline");

  assert.equal(await phone.forget(mac.id), "queued");
  assert.deepEqual(phone.snapshot().pendingUnpairIds, [mac.id]);

  await mac.start();
  assert.equal(await phone.pair(mac.code()), true);
  assert.deepEqual(phone.snapshot().pendingUnpairIds, []);
  assert.equal(secureStore.has(PENDING_UNPAIR_KEY), false);

  await phone.flushPendingUnpairs();
  await sleep(60);
  assert.equal(mac.gateway.listDevices().length, 1);
  assert.equal(phone.snapshot().state, "online");
  assert.deepEqual(await phone.rpc.request("echo", {}), { from: "Re-pair Mac" });
});

test("device.unpair only removes the calling phone and can never revoke another paired phone", async (t) => {
  const mac = await deskRig(t, "desk-unpair-05", "Shared Mac");
  const idA = await createIdentity();
  const idB = await createIdentity();
  const clientA = new MobileClient({ identity: idA, deviceId: "phone-alpha-01", deviceName: "Phone A", desktop: mac.found().desktop });
  const clientB = new MobileClient({ identity: idB, deviceId: "phone-bravo-02", deviceName: "Phone B", desktop: mac.found().desktop });
  t.after(() => {
    clientA.close();
    clientB.close();
  });

  const tokA = mac.gateway.createPairingToken().token;
  const tokB = mac.gateway.createPairingToken().token;
  await clientA.connect([{ kind: "lan", url: mac.found().endpoints.lan[0] }], { pairingToken: tokA });
  await clientB.connect([{ kind: "lan", url: mac.found().endpoints.lan[0] }], { pairingToken: tokB });
  assert.deepEqual(mac.gateway.listDevices().map((d) => d.id).sort(), ["phone-alpha-01", "phone-bravo-02"]);

  assert.equal(mac.gateway.revokeSelf({ deviceId: "phone-bravo-02", link: { id: "forged" } }), false);
  const answer = await clientA.request("device.unpair", { deviceId: "phone-bravo-02", id: "phone-bravo-02" });
  assert.deepEqual(answer, { unpaired: true });

  await waitFor(() => !clientA.connected);
  assert.deepEqual(mac.gateway.listDevices().map((d) => d.id), ["phone-bravo-02"]);
  assert.equal(clientB.connected, true);
  assert.deepEqual(await clientB.request("echo", {}), { from: "Shared Mac" });
});

test("cancelPairing works while already paired with another computer (L-40)", async (t) => {
  const first = await deskRig(t, "desk-first-01", "First Mac");
  let asked = false;
  let aborted = false;
  const second = await deskRig(t, "desk-second-02", "Second Mac", {
    onPairRequest: ({ signal }) => {
      asked = true;
      return new Promise((resolve) => {
        signal.addEventListener("abort", () => {
          aborted = true;
          resolve(false);
        }, { once: true });
      });
    },
  });
  const phone = await freshPhone(t);
  assert.equal(await phone.pair(first.code()), true);
  assert.equal(phone.snapshot().computers.length, 1);

  const pending = phone.pairFound(second.found());
  await waitFor(() => asked && phone.snapshot().pairing === true && phone.snapshot().checkCode !== null);
  phone.cancelPairing();

  assert.equal(await pending, false);
  assert.equal(phone.snapshot().pairing, false);
  assert.equal(phone.snapshot().pairError, null);
  assert.equal(phone.snapshot().computers.length, 1);
  assert.equal(phone.snapshot().state, "online");
  assert.deepEqual(await phone.rpc.request("echo", {}), { from: "First Mac" });
  await waitFor(() => aborted);
});
