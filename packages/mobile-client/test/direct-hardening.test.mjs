import assert from "node:assert/strict";
import { test } from "node:test";
import { createHello, createIdentity, DesktopGateway, finishHello, HandshakeError, MobileClient } from "../src/index.mjs";
import { startDirectServer } from "../src/node/index.mjs";
import { memoryLink, waitFor } from "./helpers.mjs";

function openRawJoiner(port, desktopId, deviceId) {
  return new Promise((resolve, reject) => {
    const ws = new WebSocket(`ws://127.0.0.1:${port}/ws`);
    const closed = new Promise((res) => {
      ws.onclose = (event) => res({ code: event.code, reason: event.reason });
    });
    ws.onerror = () => reject(new Error("raw joiner socket error"));
    ws.onopen = () => {
      ws.send(JSON.stringify({ type: "join", roomId: desktopId, deviceId, role: "mobile" }));
    };
    ws.onmessage = (event) => {
      const msg = JSON.parse(String(event.data));
      if (msg.type === "joined") {
        resolve({ ws, closed });
      }
    };
  });
}

test("S-07a: directServer evicts post-join connections that never complete a verified handshake while keeping active pair requests alive", async (t) => {
  const identity = await createIdentity();
  const desktopId = "desk-s07-timeout";
  let resolvePair = null;
  const gateway = new DesktopGateway({
    identity,
    desktop: { id: desktopId, name: "Mac" },
    handlers: { echo: async (params) => params },
    onPairRequest: () => new Promise((resolve) => {
      resolvePair = resolve;
    }),
  });
  const server = startDirectServer({
    gateway,
    desktopId,
    host: "127.0.0.1",
    handshakeTimeoutMs: 140,
  });
  t.after(() => server.close());
  const port = await server.ready;
  const desktop = { id: desktopId, publicKey: identity.publicKey };
  const candidates = [{ kind: "lan", url: `ws://127.0.0.1:${port}/ws` }];

  const squatters = [];
  for (let i = 0; i < 16; i += 1) {
    squatters.push(await openRawJoiner(port, desktopId, `squatter-dev-${String(i).padStart(2, "0")}`));
  }
  const pinger = setInterval(() => {
    for (const s of squatters) {
      if (s.ws.readyState === WebSocket.OPEN) s.ws.send(JSON.stringify({ type: "ping" }));
    }
  }, 40);
  t.after(() => {
    clearInterval(pinger);
    for (const s of squatters) s.ws.close();
  });

  assert.equal(server.connections(), 16);
  const closes = await Promise.all(squatters.map((s) => s.closed));
  clearInterval(pinger);
  for (const entry of closes) {
    assert.equal(entry.code, 4408);
  }
  assert.equal(server.connections(), 0);

  const phone = new MobileClient({ identity: await createIdentity(), deviceId: "phone-legit-001", deviceName: "Legit", desktop });
  t.after(() => phone.close());
  const connecting = phone.connect(candidates, { pairRequest: true });
  await waitFor(() => resolvePair !== null, { timeoutMs: 5000 });
  await new Promise((resolve) => setTimeout(resolve, 320));
  assert.equal(server.connections(), 1);
  resolvePair(true);
  const connected = await connecting;
  assert.equal(connected.kind, "lan");
  assert.deepEqual(await phone.request("echo", { ok: true }), { ok: true });
  await new Promise((resolve) => setTimeout(resolve, 220));
  assert.deepEqual(await phone.request("echo", { stillAlive: true }), { stillAlive: true });
});

test("S-07b: DesktopGateway does not record nonces from unauthenticated hello frames and caps seenNonces size", async () => {
  const desktopIdentity = await createIdentity();
  const pairedIdentity = await createIdentity();
  const desktop = { id: "desk-s07-nonces", publicKey: desktopIdentity.publicKey };
  const gateway = new DesktopGateway({
    identity: desktopIdentity,
    desktop: { id: desktop.id, name: "Mac" },
    devices: [{ id: "phone-paired-01", name: "Mine", publicKey: pairedIdentity.publicKey, pairedAt: 1, lastSeenAt: 1 }],
    onPairRequest: () => false,
    maxSeenNonces: 4,
  });

  for (let i = 0; i < 6; i += 1) {
    const stranger = await createIdentity();
    const link = memoryLink(gateway, { id: `stranger-${i}` });
    const plain = await createHello({ identity: stranger, desktop, deviceId: `stranger-dev-${i}`, deviceName: "S" });
    await link.conn.receive(plain.envelope);
    const badTok = await createHello({ identity: stranger, desktop, deviceId: `stranger-tok-${i}`, deviceName: "S", pairingToken: "bogus-token" });
    await link.conn.receive(badTok.envelope);
    const deniedReq = await createHello({ identity: stranger, desktop, deviceId: `stranger-req-${i}`, deviceName: "S", request: true });
    await link.conn.receive(deniedReq.envelope);
  }
  assert.equal(gateway.seenNonces.size, 0);

  const recorded = [];
  for (let i = 0; i < 6; i += 1) {
    const link = memoryLink(gateway, { id: `paired-${i}` });
    const hello = await createHello({ identity: pairedIdentity, desktop, deviceId: "phone-paired-01", deviceName: "Mine" });
    await link.conn.receive(hello.envelope);
    const welcome = await finishHello(hello.state, link.sent.at(-1));
    assert.equal(welcome.welcome.desktop.id, desktop.id);
    recorded.push(hello);
    assert.ok(gateway.seenNonces.size <= 4);
  }
  assert.equal(gateway.seenNonces.size, 4);

  const replayLink = memoryLink(gateway, { id: "replay-check" });
  await replayLink.conn.receive(recorded.at(-1).envelope);
  await assert.rejects(
    finishHello(recorded.at(-1).state, replayLink.sent.at(-1)),
    (err) => err instanceof HandshakeError && err.code === "DENIED" && err.message === "replayed",
  );
  assert.equal(gateway.stats.replayed, 1);
});

test("S-07c: LAN pair requests enforce per-source cooldown and exponential rejection backoff without penalizing phone-side cancel", async (t) => {
  let clock = Date.now();
  let asked = 0;
  let nextDecision = null;
  let pendingSignal = null;
  let unblock = null;
  const identity = await createIdentity();
  const desktopId = "desk-s07-backoff";
  const gateway = new DesktopGateway({
    identity,
    desktop: { id: desktopId, name: "Mac" },
    now: () => clock,
    onPairRequest: (req) => {
      asked += 1;
      pendingSignal = req.signal;
      if (nextDecision === "wait") {
        return new Promise((resolve) => {
          unblock = resolve;
        });
      }
      return nextDecision;
    },
  });
  const server = startDirectServer({ gateway, desktopId, host: "127.0.0.1" });
  t.after(() => server.close());
  const port = await server.ready;
  const desktop = { id: desktopId, publicKey: identity.publicKey };
  const candidates = [{ kind: "lan", url: `ws://127.0.0.1:${port}/ws` }];

  const makePhone = async (id) => new MobileClient({ identity: await createIdentity(), deviceId: id, deviceName: id, desktop });

  nextDecision = "wait";
  const slipping = await makePhone("phone-user-slip");
  const firstTry = slipping.connect(candidates, { pairRequest: true }).catch((err) => err);
  await waitFor(() => asked === 1, { timeoutMs: 5000 });
  slipping.close();
  await firstTry;
  await waitFor(() => pendingSignal?.aborted === true && gateway.pairRequest === null, { timeoutMs: 5000 });
  unblock?.(false);

  nextDecision = false;
  const immediateRetry = await makePhone("phone-user-slip");
  await assert.rejects(
    immediateRetry.connect(candidates, { pairRequest: true }),
    (err) => err instanceof HandshakeError && err.code === "DENIED" && err.message === "rejected",
  );
  assert.equal(asked, 2);

  clock += 1_000;
  const spam1 = await makePhone("attacker-rotated-01");
  await assert.rejects(
    spam1.connect(candidates, { pairRequest: true }),
    (err) => err instanceof HandshakeError && err.code === "DENIED" && err.message === "rejected",
  );
  assert.equal(asked, 2);

  clock += 15_000;
  const secondDenied = await makePhone("attacker-rotated-02");
  await assert.rejects(
    secondDenied.connect(candidates, { pairRequest: true }),
    (err) => err instanceof HandshakeError && err.code === "DENIED" && err.message === "rejected",
  );
  assert.equal(asked, 3);

  clock += 60_000;
  const spamDuring5Min = await makePhone("attacker-rotated-03");
  await assert.rejects(
    spamDuring5Min.connect(candidates, { pairRequest: true }),
    (err) => err instanceof HandshakeError && err.code === "DENIED" && err.message === "rejected",
  );
  assert.equal(asked, 3);

  const qrPhone = await makePhone("phone-qr-bypass");
  t.after(() => qrPhone.close());
  const { token } = gateway.createPairingToken();
  const qrConnected = await qrPhone.connect(candidates, { pairingToken: token });
  assert.equal(qrConnected.kind, "lan");
  qrPhone.close();

  nextDecision = true;
  const afterQrPhone = await makePhone("phone-after-qr");
  t.after(() => afterQrPhone.close());
  const pairConnected = await afterQrPhone.connect(candidates, { pairRequest: true });
  assert.equal(pairConnected.kind, "lan");
  assert.equal(asked, 4);
});
