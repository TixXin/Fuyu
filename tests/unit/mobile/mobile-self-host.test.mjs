import assert from "node:assert/strict";
import test from "node:test";
import { applyLinkSettings, normalizeRelayUrl, reachableFrom, readLinkSettings } from "../../../src/mobile/src/core/selfHost.ts";

const endpoints = { lan: ["ws://192.168.1.5:47899/ws"], tailscale: ["ws://100.64.0.2:47899/ws"], relay: { url: "wss://relay.fuyu.app/ws", room: "room-abcdefgh12345678", accessCode: "desk" } };

test("relay addresses are completed to a websocket url ending in /ws", () => {
  assert.equal(normalizeRelayUrl("relay.example.com"), "wss://relay.example.com/ws");
  assert.equal(normalizeRelayUrl(" https://relay.example.com/ "), "wss://relay.example.com/ws");
  assert.equal(normalizeRelayUrl("http://192.168.1.2:8787"), "ws://192.168.1.2:8787/ws");
  assert.equal(normalizeRelayUrl("wss://relay.example.com/fuyu/ws/"), "wss://relay.example.com/fuyu/ws");
  assert.equal(normalizeRelayUrl("ws://[::1]:8787/ws"), "ws://[::1]:8787/ws");
});

test("relay addresses the server would refuse are rejected", () => {
  for (const bad of ["", "   ", "ftp://relay.example.com", "wss://relay.example.com/ws?room=1", "wss://relay.example.com/#x", "wss://user:pw@relay.example.com", "relay example.com", "wss://"]) {
    assert.equal(normalizeRelayUrl(bad), null, bad);
  }
});

test("stored settings fall back to following the computer when broken", () => {
  assert.deepEqual(readLinkSettings(null), { mode: "auto", relayUrl: "", accessCode: "" });
  assert.deepEqual(readLinkSettings({ mode: "selfHost", relayUrl: "not a url" }), { mode: "auto", relayUrl: "", accessCode: "" });
  assert.deepEqual(readLinkSettings({ mode: "selfHost", relayUrl: "relay.me", accessCode: " code " }), { mode: "selfHost", relayUrl: "wss://relay.me/ws", accessCode: "code" });
  assert.equal(readLinkSettings({ mode: "hosted" }).mode, "auto");
});

test("following the computer keeps every path from the pairing code", () => {
  assert.equal(applyLinkSettings(endpoints, { mode: "auto", relayUrl: "", accessCode: "" }), endpoints);
});

test("direct mode drops the relay and keeps LAN and Tailscale", () => {
  assert.deepEqual(applyLinkSettings(endpoints, { mode: "direct", relayUrl: "", accessCode: "" }), { ...endpoints, relay: null });
});

test("a self-hosted relay replaces the address and access code but keeps the computer's room", () => {
  const out = applyLinkSettings(endpoints, { mode: "selfHost", relayUrl: "wss://mine.example/ws", accessCode: "" });
  assert.deepEqual(out.relay, { url: "wss://mine.example/ws", room: "room-abcdefgh12345678" });
  assert.deepEqual(out.lan, endpoints.lan);
  const coded = applyLinkSettings(endpoints, { mode: "selfHost", relayUrl: "wss://mine.example/ws", accessCode: "secret" });
  assert.equal(coded.relay?.accessCode, "secret");
});

test("a self-hosted relay is skipped when the pairing code carried no room", () => {
  const out = applyLinkSettings({ ...endpoints, relay: null }, { mode: "selfHost", relayUrl: "wss://mine.example/ws", accessCode: "" });
  assert.equal(out.relay, null);
});

test("a page served over https only keeps the links the browser lets it open", () => {
  const endpoints = { lan: ["ws://192.168.1.5:47821/ws"], tailscale: ["ws://100.64.1.2:47821/ws", "wss://desk.tail.ts.net/ws"], relay: { url: "wss://relay.example.com/ws", room: "r1" } };
  assert.deepEqual(reachableFrom(endpoints, "https:"), { lan: [], tailscale: ["wss://desk.tail.ts.net/ws"], relay: { url: "wss://relay.example.com/ws", room: "r1" } });
  assert.equal(reachableFrom({ ...endpoints, relay: { url: "ws://relay.local/ws", room: "r1" } }, "https:").relay, null);
  assert.deepEqual(reachableFrom(endpoints, "http:"), endpoints);
  assert.deepEqual(reachableFrom(endpoints, undefined), endpoints);
});
