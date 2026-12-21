import assert from "node:assert/strict";
import { test } from "node:test";
import "./phoneRuntime.mjs";

const { mergeEndpoints } = await import("../../../src/mobile/src/core/link.ts");

const STORED = { lan: ["ws://192.168.1.2:47821/ws"], tailscale: ["ws://100.64.0.2:47821/ws"], relay: { url: "wss://relay.example.com/ws", room: "room-stored-0001" } };

test("welcome addresses go through the same checks as a pairing code", () => {
  const merged = mergeEndpoints(STORED, {
    endpoints: {
      lan: ["ws://192.168.1.9:47821/ws", "http://evil.example.com/", "ws://user:pw@192.168.1.10/ws", "ws://192.168.1.11/ws?x=1", 42, "ws://192.168.1.12:47821/ws"],
      tailscale: ["javascript:alert(1)"],
      relay: { url: "wss://relay.example.com/ws", room: "room-fresh-0002", accessCode: "code" },
    },
  });
  assert.deepEqual(merged.lan, ["ws://192.168.1.9:47821/ws", "ws://192.168.1.12:47821/ws"]);
  assert.deepEqual(merged.tailscale, []);
  assert.deepEqual(merged.relay, { url: "wss://relay.example.com/ws", room: "room-fresh-0002", accessCode: "code" });
});

test("a welcome with a flood of addresses keeps at most eight of each kind", () => {
  const many = Array.from({ length: 50 }, (_, i) => `ws://10.0.0.${i + 1}:47821/ws`);
  const merged = mergeEndpoints(STORED, { endpoints: { lan: many, tailscale: many } });
  assert.equal(merged.lan.length, 8);
  assert.equal(merged.tailscale.length, 8);
  assert.deepEqual(merged.relay, STORED.relay, "no relay field keeps the stored relay");
});

test("a malformed welcome keeps what was stored, and an explicit null relay clears it", () => {
  assert.deepEqual(mergeEndpoints(STORED, { endpoints: { lan: "ws://10.0.0.1/ws", tailscale: { a: 1 }, relay: { url: "https://relay.example.com", room: "room-x-000001" } } }), STORED);
  assert.deepEqual(mergeEndpoints(STORED, { endpoints: { relay: { url: "wss://relay.example.com/ws", room: "bad room" } } }).relay, STORED.relay);
  assert.equal(mergeEndpoints(STORED, { endpoints: { relay: null } }).relay, null);
  assert.deepEqual(mergeEndpoints(STORED, null), STORED);
  assert.deepEqual(mergeEndpoints(STORED, { endpoints: "nope" }), STORED);
});
