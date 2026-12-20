import assert from "node:assert/strict";
import test from "node:test";
import { createIdentity, DesktopGateway, HandshakeError, MobileClient } from "../../../packages/mobile-client/src/index.mjs";

function timerRig() {
  let nextId = 1;
  const active = new Map();
  return {
    schedule: (fn, ms) => {
      const id = nextId++;
      active.set(id, { fn, ms });
      return id;
    },
    cancel: (id) => active.delete(id),
    size: () => active.size,
    fireAll: () => {
      const entries = [...active.entries()];
      active.clear();
      for (const [, entry] of entries) entry.fn();
      return entries.length;
    },
  };
}

function attached(kind, open = async () => ({ t: "noop" }), clientOptions = {}) {
  const ws = { sent: [], closed: false, onmessage: null, onclose: null, send(text) { this.sent.push(text); }, close() { this.closed = true; } };
  const client = new MobileClient({ identity: null, deviceId: "phone-1", deviceName: "Phone", desktop: { id: "desk-1" }, ...clientOptions });
  const channel = { seal: async (message, extra) => ({ type: "cipher", ...extra }), open };
  client.attach({ kind, url: "ws://relay/ws", ws }, { channel, welcome: {} });
  const drops = [];
  let onDrop = null;
  const dropped = new Promise((resolve) => {
    onDrop = resolve;
  });
  client.onClose((error) => {
    drops.push(error.code);
    onDrop(error);
  });
  const deliver = (message) => ws.onmessage({ data: JSON.stringify(message) });
  return { client, ws, drops, dropped, deliver };
}

async function pairedGateway(desktopId, deviceId, handlers = {}) {
  const desktopIdentity = await createIdentity();
  const phoneIdentity = await createIdentity();
  const desktop = { id: desktopId, name: "Desk", publicKey: desktopIdentity.publicKey };
  const gateway = new DesktopGateway({
    identity: desktopIdentity,
    desktop,
    devices: [{ id: deviceId, name: "Phone", publicKey: phoneIdentity.publicKey, pairedAt: 1, lastSeenAt: 1 }],
    handlers,
  });
  const client = new MobileClient({ identity: phoneIdentity, deviceId, deviceName: "Phone", desktop });
  const dialWith = (ws, room = "r-1") =>
    client.connect(
      [{ kind: "relay", url: "ws://relay/ws", room }],
      { dial: async () => ({ kind: "relay", url: "ws://relay/ws", ws, peers: [{ deviceId: desktop.id, role: "desktop" }] }) },
    );
  const makeWs = (onSend) => ({ readyState: 1, onmessage: null, onclose: null, close() { this.readyState = 3; }, send: onSend });
  return { desktop, gateway, client, dialWith, makeWs };
}

test("the phone drops a relay link when the desktop leaves the room", () => {
  const { client, ws, drops, deliver } = attached("relay");
  deliver({ type: "peer-left", deviceId: "phone-2", role: "mobile" });
  assert.equal(client.connected, true);
  deliver({ type: "peer-left", deviceId: "desk-1", role: "desktop" });
  assert.equal(client.connected, false);
  assert.equal(ws.closed, true);
  assert.deepEqual(drops, ["DISCONNECTED"]);
});

test("the phone drops a relay link when the relay says the desktop is not there", () => {
  const { client, drops, deliver } = attached("relay");
  deliver({ type: "error", code: "PEER_NOT_FOUND", to: "someone-else" });
  assert.equal(client.connected, true);
  deliver({ type: "error", code: "PEER_NOT_FOUND", to: "desk-1", message: "target peer is not connected" });
  assert.equal(client.connected, false);
  assert.deepEqual(drops, ["DISCONNECTED"]);
});

test("a direct link ignores relay notices", () => {
  const { client, ws, deliver } = attached("lan");
  deliver({ type: "peer-left", deviceId: "desk-1", role: "desktop" });
  assert.equal(client.connected, true);
  assert.equal(ws.closed, false);
});

test("an in-flight cipher reply resolves before relay peer-left or error drops the link", async () => {
  for (const notice of [
    { frame: { type: "peer-left", deviceId: "desk-1", role: "desktop" }, expectedCode: "DISCONNECTED" },
    { frame: { type: "error", code: "RATE_LIMITED" }, expectedCode: "RATE_LIMITED" },
  ]) {
    let finishOpen = null;
    const opened = new Promise((resolve) => { finishOpen = resolve; });
    const { client, ws, drops, dropped, deliver } = attached("relay", () => opened);
    const pending = client.request("device.unpair");
    await Promise.resolve();
    deliver({ type: "cipher", from: "desk-1", seq: 1 });
    deliver(notice.frame);
    assert.equal(ws.closed, true);
    finishOpen({ t: "res", id: 1, ok: true, r: { unpaired: true } });
    assert.deepEqual(await pending, { unpaired: true });
    const dropError = await dropped;
    assert.equal(dropError.code, notice.expectedCode);
    assert.equal(client.connected, false);
    assert.deepEqual(drops, [notice.expectedCode]);
  }
});

test("a relay handshake sends a fresh hello nonce when the desktop rejoins after seeing the first hello", async () => {
  const { desktop, gateway, client, dialWith, makeWs } = await pairedGateway("desk-rejoin-1", "phone-rejoin-1");
  const deadSent = [];
  const deadConn = gateway.attach({ id: "relay:dead", kind: "relay", shared: true, send: (frame) => deadSent.push(frame), close: () => undefined });
  const liveConn = gateway.attach({ id: "relay:live", kind: "relay", shared: true, send: (frame) => ws.onmessage?.({ data: JSON.stringify({ ...frame, from: desktop.id }) }), close: () => undefined });
  let hellos = 0;
  let firstSeen = null;
  const firstProcessed = new Promise((resolve) => { firstSeen = resolve; });
  const ws = makeWs((text) => {
    const frame = JSON.parse(text);
    hellos += 1;
    if (hellos === 1) void deadConn.receive(frame, "phone-rejoin-1").then(() => firstSeen());
    else void liveConn.receive(frame, "phone-rejoin-1");
  });
  const connecting = dialWith(ws, "r-rejoin");
  await firstProcessed;
  assert.equal(deadSent.length, 1);
  deadConn.detach();
  ws.onmessage({ data: JSON.stringify({ type: "peer-joined", deviceId: desktop.id, role: "desktop" }) });
  const result = await connecting;
  assert.equal(result.kind, "relay");
  assert.equal(gateway.stats.replayed, 0);
  client.close();
  liveConn.detach();
});

test("a throwing event listener during in-flight drain never prevents link drop or later in-flight replies", async () => {
  for (const trigger of [
    { run: ({ deliver }) => deliver({ type: "peer-left", deviceId: "desk-1", role: "desktop" }), expectedCode: "DISCONNECTED" },
    { run: ({ deliver }) => deliver({ type: "error", code: "RATE_LIMITED" }), expectedCode: "RATE_LIMITED" },
    { run: ({ ws }) => ws.onclose(), expectedCode: "DISCONNECTED" },
  ]) {
    let finishFirst = null;
    let finishSecond = null;
    const first = new Promise((resolve) => { finishFirst = resolve; });
    const second = new Promise((resolve) => { finishSecond = resolve; });
    const { client, ws, drops, dropped, deliver } = attached("relay", (frame) => (frame.seq === 1 ? first : second));
    client.on("agents.changed", () => { throw new Error("listener boom"); });
    const pending = client.request("device.unpair");
    await Promise.resolve();
    deliver({ type: "cipher", from: "desk-1", seq: 1 });
    deliver({ type: "cipher", from: "desk-1", seq: 2 });
    trigger.run({ deliver, ws });
    finishFirst({ t: "evt", n: "agents.changed", d: {} });
    finishSecond({ t: "res", id: 1, ok: true, r: { unpaired: true } });
    assert.deepEqual(await pending, { unpaired: true });
    const dropError = await dropped;
    assert.equal(dropError.code, trigger.expectedCode);
    assert.equal(client.connected, false);
    assert.deepEqual(drops, [trigger.expectedCode]);
  }
});

test("a hung in-flight open still drops the link once the drain timeout fires", () => {
  const timers = timerRig();
  const { client, ws, drops, deliver } = attached("relay", () => new Promise(() => undefined), { schedule: timers.schedule, cancel: timers.cancel });
  deliver({ type: "cipher", from: "desk-1", seq: 1 });
  deliver({ type: "peer-left", deviceId: "desk-1", role: "desktop" });
  assert.equal(ws.closed, true);
  assert.equal(client.connected, false);
  assert.deepEqual(drops, []);
  assert.equal(timers.size(), 1);
  assert.equal(timers.fireAll(), 1);
  assert.deepEqual(drops, ["DISCONNECTED"]);
});

test("while draining, connected is false and new requests fail immediately without writing to the closing socket", async () => {
  let finishOpen = null;
  const { client, ws, dropped, deliver } = attached("relay", () => new Promise((resolve) => { finishOpen = resolve; }));
  await Promise.resolve();
  deliver({ type: "cipher", from: "desk-1", seq: 1 });
  deliver({ type: "peer-left", deviceId: "desk-1", role: "desktop" });
  assert.equal(ws.closed, true);
  assert.equal(client.connected, false);
  const sentBefore = ws.sent.length;
  await assert.rejects(client.request("desktop.about"), (error) => error.code === "DISCONNECTED");
  assert.equal(ws.sent.length, sentBefore);
  finishOpen({ t: "noop" });
  await dropped;
});

test("a late welcome for an earlier hello still completes the handshake while anti-replay holds", async () => {
  const { desktop, gateway, client, dialWith, makeWs } = await pairedGateway("desk-late-welcome", "phone-late-1", { echo: async (params) => params });
  const held = [];
  const sentHellos = [];
  let relayLive = false;
  let secondHelloSent = null;
  const secondSent = new Promise((resolve) => { secondHelloSent = resolve; });
  const ws = makeWs((text) => {
    const frame = JSON.parse(text);
    if (sentHellos.length < 2) {
      sentHellos.push(frame);
      if (sentHellos.length === 1) void conn.receive(frame, "phone-late-1");
      else secondHelloSent();
      return;
    }
    void conn.receive({ ...frame, from: "phone-late-1" });
  });
  let firstHeld = null;
  const gotFirstHeld = new Promise((resolve) => { firstHeld = resolve; });
  const conn = gateway.attach({
    id: "relay:late",
    kind: "relay",
    shared: true,
    send: (frame) => {
      if (!relayLive) {
        held.push(frame);
        firstHeld();
      } else {
        ws.onmessage?.({ data: JSON.stringify({ ...frame, from: desktop.id }) });
      }
    },
    close: () => undefined,
  });
  const connecting = dialWith(ws, "r-late");
  await gotFirstHeld;
  ws.onmessage({ data: JSON.stringify({ type: "peer-joined", deviceId: desktop.id, role: "desktop" }) });
  await secondSent;
  assert.equal(sentHellos.length, 2);
  assert.notEqual(sentHellos[0].data, sentHellos[1].data);
  relayLive = true;
  ws.onmessage({ data: JSON.stringify({ ...held[0], from: desktop.id }) });
  const result = await connecting;
  assert.equal(result.kind, "relay");
  assert.deepEqual(await client.request("echo", { ok: 1 }), { ok: 1 });
  client.close();

  const replayFrames = [];
  const replayConn = gateway.attach({ id: "relay:replay", kind: "relay", shared: true, send: (frame) => replayFrames.push(frame), close: () => undefined });
  await replayConn.receive(sentHellos[0], "phone-late-1");
  assert.equal(gateway.stats.replayed, 1);
  assert.equal(replayFrames.length, 1);
  replayConn.detach();
  conn.detach();
});

test("a superseded hello denial is ignored while the latest hello succeeds, and an unauthenticated welcome still fails", async () => {
  const { desktop, gateway, client, dialWith, makeWs } = await pairedGateway("desk-superseded", "phone-superseded-1");
  const replies = [];
  const sentHellos = [];
  let secondHello = null;
  const gotSecond = new Promise((resolve) => { secondHello = resolve; });
  let twoReplies = null;
  const gotTwoReplies = new Promise((resolve) => { twoReplies = resolve; });
  const conn = gateway.attach({
    id: "relay:sup",
    kind: "relay",
    shared: true,
    send: (frame) => {
      replies.push(frame);
      if (replies.length === 2) twoReplies();
    },
    close: () => undefined,
  });
  const ws = makeWs((text) => {
    const frame = JSON.parse(text);
    sentHellos.push(frame);
    if (sentHellos.length === 1) void conn.receive(frame, "phone-superseded-1").then(() => conn.receive(frame, "phone-superseded-1"));
    else if (sentHellos.length === 2) void conn.receive(frame, "phone-superseded-1").then(() => secondHello());
  });
  const connecting = dialWith(ws, "r-sup");
  await gotTwoReplies;
  ws.onmessage({ data: JSON.stringify({ type: "peer-joined", deviceId: desktop.id, role: "desktop" }) });
  await gotSecond;
  ws.onmessage({ data: JSON.stringify({ ...replies[1], from: desktop.id }) });
  ws.onmessage({ data: JSON.stringify({ ...replies[2], from: desktop.id }) });
  assert.equal((await connecting).kind, "relay");
  client.close();

  const badWs = makeWs((text) => {
    const frame = JSON.parse(text);
    void conn.receive(frame, "phone-superseded-1").then(() => {
      badWs.onmessage?.({ data: JSON.stringify({ ...replies.at(-1), data: "AAAA", from: desktop.id }) });
    });
  });
  await assert.rejects(dialWith(badWs, "r-bad"), (error) => error instanceof HandshakeError && error.code === "BAD_WELCOME");
  conn.detach();
});

test("a late PEER_NOT_FOUND while a fresh hello is being generated does not resend the previous hello", async () => {
  const { desktop, gateway, client, dialWith, makeWs } = await pairedGateway("desk-missed-seq", "phone-missed-1");
  const sent = [];
  let firstDone = null;
  const firstProcessed = new Promise((resolve) => { firstDone = resolve; });
  const deadConn = gateway.attach({ id: "relay:dead-seq", kind: "relay", shared: true, send: () => undefined, close: () => undefined });
  const liveConn = gateway.attach({ id: "relay:live-seq", kind: "relay", shared: true, send: (frame) => ws.onmessage?.({ data: JSON.stringify({ ...frame, from: desktop.id }) }), close: () => undefined });
  const ws = makeWs((text) => {
    const frame = JSON.parse(text);
    sent.push(text);
    if (sent.length === 1) void deadConn.receive(frame, "phone-missed-1").then(() => firstDone());
    else void liveConn.receive(frame, "phone-missed-1");
  });
  const connecting = dialWith(ws, "r-seq");
  await firstProcessed;
  deadConn.detach();
  ws.onmessage({ data: JSON.stringify({ type: "peer-joined", deviceId: desktop.id, role: "desktop" }) });
  ws.onmessage({ data: JSON.stringify({ type: "error", code: "PEER_NOT_FOUND", to: desktop.id }) });
  ws.onmessage({ data: JSON.stringify({ type: "peer-joined", deviceId: desktop.id, role: "desktop" }) });
  assert.equal((await connecting).kind, "relay");
  assert.equal(gateway.stats.replayed, 0);
  assert.equal(sent.length, 2);
  assert.notEqual(sent[0], sent[1]);
  client.close();
  liveConn.detach();
});
