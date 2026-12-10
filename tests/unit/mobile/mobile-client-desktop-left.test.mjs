import assert from "node:assert/strict";
import test from "node:test";
import { MobileClient } from "../../../packages/mobile-client/src/index.mjs";

function attached(kind) {
  const ws = { sent: [], closed: false, onmessage: null, onclose: null, send(text) { this.sent.push(text); }, close() { this.closed = true; } };
  const client = new MobileClient({ identity: null, deviceId: "phone-1", deviceName: "Phone", desktop: { id: "desk-1" } });
  const channel = { seal: async (message, extra) => ({ type: "cipher", ...extra }), open: async () => ({ t: "noop" }) };
  client.attach({ kind, url: "ws://relay/ws", ws }, { channel, welcome: {} });
  const drops = [];
  client.onClose((error) => drops.push(error.code));
  const deliver = (message) => ws.onmessage({ data: JSON.stringify(message) });
  return { client, ws, drops, deliver };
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
