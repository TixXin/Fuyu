import assert from "node:assert/strict";
import { test } from "node:test";
import { createHello, createIdentity, DesktopGateway, finishHello, HandshakeError, MobileClient } from "../src/index.mjs";
import { startDirectServer } from "../src/node/index.mjs";
import { memoryLink, waitFor } from "./helpers.mjs";

const BUSY_MACHINE = { timeoutMs: 10_000 };

function createTimerRig() {
  let nextId = 1;
  const active = new Map();
  return {
    set(fn, ms) {
      const id = nextId++;
      active.set(id, { fn, ms });
      return id;
    },
    clear(id) {
      active.delete(id);
    },
    count(ms) {
      let total = 0;
      for (const entry of active.values()) {
        if (entry.ms === ms) total += 1;
      }
      return total;
    },
    fire(ms) {
      const batch = [...active.entries()].filter(([, entry]) => entry.ms === ms);
      for (const [id, entry] of batch) {
        if (!active.has(id)) continue;
        active.delete(id);
        entry.fn();
      }
      return batch.length;
    },
  };
}

function openRawJoiner(port, desktopId, deviceId) {
  return new Promise((resolve, reject) => {
    const ws = new WebSocket(`ws://127.0.0.1:${port}/ws`);
    let pongResolver = null;
    const pong = new Promise((res) => {
      pongResolver = res;
    });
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
        resolve({ ws, closed, pong });
      } else if (msg.type === "pong") {
        pongResolver?.();
      }
    };
  });
}

test("S-07a: directServer evicts post-join connections that never complete a verified handshake while keeping active pair requests alive", async (t) => {
  const identity = await createIdentity();
  const desktopId = "desk-s07-timeout";
  const timers = createTimerRig();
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
    setTimer: timers.set,
    clearTimer: timers.clear,
  });
  t.after(() => server.close());
  const port = await server.ready;
  const desktop = { id: desktopId, publicKey: identity.publicKey };
  const candidates = [{ kind: "lan", url: `ws://127.0.0.1:${port}/ws` }];

  const squatters = await Promise.all(
    Array.from({ length: 16 }, (_, i) => openRawJoiner(port, desktopId, `squatter-dev-${String(i).padStart(2, "0")}`)),
  );
  t.after(() => {
    for (const s of squatters) s.ws.close();
  });

  assert.equal(server.connections(), 16);
  for (const s of squatters) {
    if (s.ws.readyState === WebSocket.OPEN) s.ws.send(JSON.stringify({ type: "ping" }));
  }
  await Promise.all(squatters.map((s) => s.pong));
  assert.equal(timers.count(140), 16);
  assert.equal(timers.fire(140), 16);

  const closes = await Promise.all(squatters.map((s) => s.closed));
  for (const entry of closes) {
    assert.equal(entry.code, 4408);
  }
  assert.equal(server.connections(), 0);

  const phone = new MobileClient({ identity: await createIdentity(), deviceId: "phone-legit-001", deviceName: "Legit", desktop });
  t.after(() => phone.close());
  let connectError = null;
  const connecting = phone.connect(candidates, { pairRequest: true, confirmCode: () => true });
  connecting.catch((err) => {
    connectError = err;
  });
  await waitFor(() => {
    if (connectError) throw connectError;
    return resolvePair !== null;
  }, BUSY_MACHINE);
  await waitFor(() => gateway.pairRequest?.confirmId != null, BUSY_MACHINE);

  for (let round = 0; round < 3; round += 1) {
    assert.equal(timers.fire(140), 1);
    assert.equal(server.connections(), 1);
    assert.equal(timers.count(140), 1);
  }

  resolvePair(true);
  await waitFor(() => gateway.pairRequest === null, BUSY_MACHINE);
  assert.equal(timers.fire(140), 1);
  const connected = await connecting;
  assert.equal(connected.kind, "lan");
  assert.deepEqual(await phone.request("echo", { ok: true }), { ok: true });
  timers.fire(140);
  assert.deepEqual(await phone.request("echo", { stillAlive: true }), { stillAlive: true });

  const realServer = startDirectServer({
    gateway: new DesktopGateway({ identity, desktop: { id: desktopId, name: "Mac" } }),
    desktopId,
    host: "127.0.0.1",
    handshakeTimeoutMs: 60,
  });
  t.after(() => realServer.close());
  const realPort = await realServer.ready;
  const realSquatter = await openRawJoiner(realPort, desktopId, "squatter-real-01");
  t.after(() => realSquatter.ws.close());
  assert.equal((await realSquatter.closed).code, 4408);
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

test("S-07c: LAN pair requests enforce per-source cooldown and exponential rejection backoff, and leaving after the code was shown counts as a failure", async (t) => {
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
  const firstTry = slipping.connect(candidates, { pairRequest: true, confirmCode: () => true }).catch((err) => err);
  await waitFor(() => asked === 1, BUSY_MACHINE);
  slipping.close();
  await firstTry;
  await waitFor(() => pendingSignal?.aborted === true && gateway.pairRequest === null, BUSY_MACHINE);
  unblock?.(false);

  const immediateRetry = await makePhone("phone-user-slip");
  await assert.rejects(
    immediateRetry.connect(candidates, { pairRequest: true, confirmCode: () => true }),
    (err) => err instanceof HandshakeError && err.code === "DENIED" && err.message === "rate-limited",
  );
  assert.equal(asked, 1, "leaving after the code was shown counts as a failure, so the retry is not asked");

  clock += 15_000;
  nextDecision = false;
  const deniedOnce = await makePhone("phone-user-slip");
  await assert.rejects(
    deniedOnce.connect(candidates, { pairRequest: true, confirmCode: () => true }),
    (err) => err instanceof HandshakeError && err.code === "DENIED" && err.message === "rejected",
  );
  assert.equal(asked, 2);

  clock += 1_000;
  const spam1 = await makePhone("attacker-rotated-01");
  await assert.rejects(
    spam1.connect(candidates, { pairRequest: true, confirmCode: () => true }),
    (err) => err instanceof HandshakeError && err.code === "DENIED" && err.message === "rate-limited",
  );
  assert.equal(asked, 2);

  clock += 300_000;
  const secondDenied = await makePhone("attacker-rotated-02");
  await assert.rejects(
    secondDenied.connect(candidates, { pairRequest: true, confirmCode: () => true }),
    (err) => err instanceof HandshakeError && err.code === "DENIED" && err.message === "rejected",
  );
  assert.equal(asked, 3);

  clock += 60_000;
  const spamDuring15Min = await makePhone("attacker-rotated-03");
  await assert.rejects(
    spamDuring15Min.connect(candidates, { pairRequest: true, confirmCode: () => true }),
    (err) => err instanceof HandshakeError && err.code === "DENIED" && err.message === "rate-limited",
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
  const pairConnected = await afterQrPhone.connect(candidates, { pairRequest: true, confirmCode: () => true });
  assert.equal(pairConnected.kind, "lan");
  assert.equal(asked, 4);
});

test("S-07d: MobileClient rejects connect when socket closes while finishHello is still in flight", async () => {
  const desktopIdentity = await createIdentity();
  const phoneIdentity = await createIdentity();
  const desktopId = "desk-s07-close-race";
  const desktop = { id: desktopId, publicKey: desktopIdentity.publicKey };
  const gateway = new DesktopGateway({
    identity: desktopIdentity,
    desktop: { id: desktopId, name: "Mac" },
    devices: [{ id: "phone-close-race", name: "Phone", publicKey: phoneIdentity.publicKey, pairedAt: 1, lastSeenAt: 1 }],
  });

  class CloseAfterWelcomeWebSocket {
    constructor() {
      this.readyState = 1;
      queueMicrotask(() => this.onopen?.());
    }

    send(raw) {
      const msg = JSON.parse(raw);
      if (msg.type === "join") {
        queueMicrotask(() => this.onmessage?.({ data: JSON.stringify({ type: "joined", deviceId: msg.deviceId, role: "mobile", peers: [{ deviceId: desktopId, role: "desktop" }] }) }));
        return;
      }
      if (msg.type === "cipher") {
        const link = memoryLink(gateway, { id: "close-race-link" });
        void link.conn.receive(msg).then(() => {
          const reply = link.sent.at(-1);
          this.onmessage?.({ data: JSON.stringify(reply) });
          this.readyState = 3;
          this.onclose?.({ code: 4408, reason: "handshake timeout" });
        });
      }
    }

    close() {
      this.readyState = 3;
    }
  }

  const phone = new MobileClient({
    identity: phoneIdentity,
    deviceId: "phone-close-race",
    deviceName: "Phone",
    desktop,
    WebSocketImpl: CloseAfterWelcomeWebSocket,
  });
  await assert.rejects(
    phone.connect([{ kind: "lan", url: "ws://127.0.0.1:1/ws" }]),
    (err) => err instanceof HandshakeError && err.code === "CLOSED",
  );
  assert.equal(phone.connected, false);
});

test("S-07e: directServer re-arms handshake timeout when an already-verified link sends a new hello", async (t) => {
  const desktopIdentity = await createIdentity();
  const phoneIdentity = await createIdentity();
  const desktopId = "desk-s07-rehello";
  const timers = createTimerRig();
  const gateway = new DesktopGateway({
    identity: desktopIdentity,
    desktop: { id: desktopId, name: "Mac" },
    devices: [{ id: "phone-rehello-1", name: "Phone", publicKey: phoneIdentity.publicKey, pairedAt: 1, lastSeenAt: 1 }],
  });
  const server = startDirectServer({
    gateway,
    desktopId,
    host: "127.0.0.1",
    handshakeTimeoutMs: 140,
    setTimer: timers.set,
    clearTimer: timers.clear,
  });
  t.after(() => server.close());
  const port = await server.ready;
  const desktop = { id: desktopId, publicKey: desktopIdentity.publicKey };

  const raw = await openRawJoiner(port, desktopId, "phone-rehello-1");
  t.after(() => raw.ws.close());
  const replies = [];
  raw.ws.onmessage = (event) => replies.push(JSON.parse(String(event.data)));

  const first = await createHello({ identity: phoneIdentity, desktop, deviceId: "phone-rehello-1", deviceName: "Phone" });
  raw.ws.send(JSON.stringify(first.envelope));
  await waitFor(() => replies.length === 1, BUSY_MACHINE);
  const { channel } = await finishHello(first.state, replies[0]);
  raw.ws.send(JSON.stringify(await channel.seal({ t: "ready" })));
  await waitFor(() => gateway.activeSessions().length === 1 && timers.count(140) === 0, BUSY_MACHINE);

  const second = await createHello({ identity: phoneIdentity, desktop, deviceId: "phone-rehello-1", deviceName: "Phone" });
  raw.ws.send(JSON.stringify(second.envelope));
  await waitFor(() => replies.length === 2, BUSY_MACHINE);
  await waitFor(() => gateway.activeSessions().length === 0, BUSY_MACHINE);
  assert.equal(timers.count(140), 1);

  const third = await createHello({ identity: phoneIdentity, desktop, deviceId: "phone-rehello-1", deviceName: "Phone" });
  raw.ws.send(JSON.stringify(third.envelope));
  await waitFor(() => replies.length === 3, BUSY_MACHINE);
  assert.equal(timers.count(140), 1);
  assert.equal(timers.fire(140), 1);
  assert.equal((await raw.closed).code, 4408);
});
