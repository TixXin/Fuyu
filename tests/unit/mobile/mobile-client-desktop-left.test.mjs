import assert from "node:assert/strict";
import test from "node:test";
import { createIdentity, DesktopGateway, MobileClient } from "../../../packages/mobile-client/src/index.mjs";

function attached(kind, open = async () => ({ t: "noop" })) {
  const ws = { sent: [], closed: false, onmessage: null, onclose: null, send(text) { this.sent.push(text); }, close() { this.closed = true; } };
  const client = new MobileClient({ identity: null, deviceId: "phone-1", deviceName: "Phone", desktop: { id: "desk-1" } });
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
    const opened = new Promise((resolve) => {
      finishOpen = resolve;
    });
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
  const desktopIdentity = await createIdentity();
  const phoneIdentity = await createIdentity();
  const desktop = { id: "desk-rejoin-1", name: "Desk", publicKey: desktopIdentity.publicKey };
  const gateway = new DesktopGateway({
    identity: desktopIdentity,
    desktop,
    devices: [{ id: "phone-rejoin-1", name: "Phone", publicKey: phoneIdentity.publicKey, pairedAt: 1, lastSeenAt: 1 }],
  });
  const deadSent = [];
  const deadLink = { id: "relay:dead", kind: "relay", shared: true, send: (frame) => deadSent.push(frame), close: () => undefined };
  const deadConn = gateway.attach(deadLink);
  const liveLink = { id: "relay:live", kind: "relay", shared: true, send: (frame) => ws.onmessage?.({ data: JSON.stringify({ ...frame, from: desktop.id }) }), close: () => undefined };
  const liveConn = gateway.attach(liveLink);
  let hellos = 0;
  let firstSeen = null;
  const firstProcessed = new Promise((resolve) => {
    firstSeen = resolve;
  });
  const ws = {
    readyState: 1,
    onmessage: null,
    onclose: null,
    close() {
      this.readyState = 3;
    },
    send(text) {
      const frame = JSON.parse(text);
      hellos += 1;
      if (hellos === 1) {
        void deadConn.receive(frame, "phone-rejoin-1").then(() => firstSeen());
      } else {
        void liveConn.receive(frame, "phone-rejoin-1");
      }
    },
  };
  const client = new MobileClient({ identity: phoneIdentity, deviceId: "phone-rejoin-1", deviceName: "Phone", desktop });
  const connecting = client.connect(
    [{ kind: "relay", url: "ws://relay/ws", room: "r-rejoin" }],
    { dial: async () => ({ kind: "relay", url: "ws://relay/ws", ws, peers: [{ deviceId: desktop.id, role: "desktop" }] }) },
  );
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
