import assert from "node:assert/strict";
import { test } from "node:test";
import { createIdentity, DesktopGateway } from "../../../packages/mobile-client/src/index.mjs";
import { createRelayServer } from "../../../packages/mobile-relay/src/relay.mjs";
import { connectRelayClient } from "../../../packages/mobile-relay/test/wsClient.mjs";
import { createRelayPool } from "../../../plugins/v3/official/mobile-bridge/src/relayPool.ts";
import { newProvedRoom } from "../../../plugins/v3/official/mobile-bridge/src/roomState.ts";

async function until(check, timeoutMs = 8000) {
  const started = Date.now();
  while (Date.now() - started < timeoutMs) {
    const value = await check();
    if (value) return value;
    await new Promise((resolve) => setTimeout(resolve, 25));
  }
  return null;
}

async function roomHasDesktop(relayPort, roomId) {
  const probe = await connectRelayClient(relayPort);
  try {
    probe.sendJson({ type: "join", roomId, deviceId: `probe_${Math.random().toString(36).slice(2, 10)}`, role: "mobile" });
    const msg = await probe.nextMessage();
    return msg.body.type === "joined" && (msg.body.peers ?? []).some((peer) => peer.role === "desktop");
  } finally {
    probe.destroy();
  }
}

async function setup(t, onGap = () => {}) {
  const relay = createRelayServer({ env: { FUYU_RELAY_MODE: "official" }, config: { port: 0, host: "127.0.0.1", metricsPort: 0, maxUpgradesPerWindow: 1000 } });
  const { port } = await relay.listen();
  const identity = await createIdentity();
  const gateway = new DesktopGateway({ identity, desktop: { id: "desk-pool", name: "Desk" }, handlers: {} });
  const active = await newProvedRoom();
  let pool = null;
  pool = createRelayPool({
    gateway,
    rooms: { active: () => active, retiring: () => [], rotate: async () => active, confirm: () => false, pruneExpired: () => false },
    url: `ws://127.0.0.1:${port}/ws`,
    desktopId: "desk-pool",
    officialMode: true,
    schedule: (run, ms) => {
      if (ms === 300) queueMicrotask(() => onGap(pool));
      return () => undefined;
    },
    onStatus: () => {},
  });
  t.after(async () => {
    pool.stop();
    await relay.close();
  });
  return { gateway, pool, port };
}

test("a session change while the pairing room is still opening does not close it", async (t) => {
  const { gateway, pool, port } = await setup(t, (target) => target.onSessionsChanged([]));
  const room = await pool.openPairingRoom();
  gateway.createPairingToken();
  assert.ok(await until(() => roomHasDesktop(port, room)), "the desktop never stayed in the new pairing room");
});

test("once the pairing token is cancelled, a session change still closes the pairing room", async (t) => {
  const { gateway, pool, port } = await setup(t);
  const room = await pool.openPairingRoom();
  gateway.createPairingToken();
  assert.ok(await until(() => roomHasDesktop(port, room)));
  pool.onSessionsChanged([]);
  assert.equal(await roomHasDesktop(port, room), true, "an unused token must keep the room open");
  gateway.cancelPairing();
  pool.onSessionsChanged([]);
  assert.ok(await until(async () => !(await roomHasDesktop(port, room))), "the room stayed open after the token was gone");
});

test("cancelling pairing closes the pairing room right after it opened", async (t) => {
  const { pool, port } = await setup(t);
  const room = await pool.openPairingRoom();
  assert.ok(await until(() => roomHasDesktop(port, room)));
  pool.closePairingRoom();
  assert.ok(await until(async () => !(await roomHasDesktop(port, room))));
});

test("a session change while the phone's hello is still being answered does not close its pairing room", async (t) => {
  const { gateway, pool, port } = await setup(t);
  const room = await pool.openPairingRoom();
  gateway.createPairingToken();
  assert.ok(await until(() => roomHasDesktop(port, room)));
  gateway.cancelPairing();
  const done = gateway.trackHello(`relay:pair:${room}`);
  pool.onSessionsChanged([]);
  assert.equal(await roomHasDesktop(port, room), true, "the room was closed under a hello that is still in flight");
  done();
  pool.onSessionsChanged([]);
  assert.ok(await until(async () => !(await roomHasDesktop(port, room))), "the room stayed open after the hello finished with no session");
});
