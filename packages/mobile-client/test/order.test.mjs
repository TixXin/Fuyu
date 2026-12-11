import assert from "node:assert/strict";
import { test } from "node:test";
import { candidatesFor, orderCandidates } from "../src/index.mjs";

const endpoints = {
  lan: ["ws://192.168.1.20:47321/ws", "ws://10.0.0.5:47321/ws"],
  tailscale: ["ws://100.64.0.9:47321/ws"],
  relay: { url: "wss://relay.example/ws", room: "room-order-0001" },
};
const all = candidatesFor(endpoints);
const urls = (list) => list.map((candidate) => candidate.url);

test("with nothing known the pairing order stands: LAN, then Tailscale, then the relay", () => {
  assert.deepEqual(urls(orderCandidates(all)), urls(all));
  assert.deepEqual(urls(orderCandidates(all, { network: "wifi" })), urls(all));
});

test("on cellular the LAN addresses are dropped so the relay does not wait out their 1.5 s timeout", () => {
  assert.deepEqual(urls(orderCandidates(all, { network: "cellular" })), ["ws://100.64.0.9:47321/ws", "wss://relay.example/ws"]);
});

test("on cellular with only LAN addresses they are kept, a VPN may still reach them", () => {
  const lanOnly = candidatesFor({ lan: endpoints.lan });
  assert.deepEqual(urls(orderCandidates(lanOnly, { network: "cellular" })), endpoints.lan);
});

test("the link that worked last time goes first, so a phone that last used the relay does not wait on LAN", () => {
  assert.deepEqual(urls(orderCandidates(all, { last: { kind: "relay", url: "wss://relay.example/ws" } })), [
    "wss://relay.example/ws",
    "ws://192.168.1.20:47321/ws",
    "ws://10.0.0.5:47321/ws",
    "ws://100.64.0.9:47321/ws",
  ]);
});

test("among several LAN addresses the one that answered last time goes first", () => {
  assert.deepEqual(urls(orderCandidates(all, { network: "wifi", last: { kind: "lan", url: "ws://10.0.0.5:47321/ws", network: "wifi" } })), [
    "ws://10.0.0.5:47321/ws",
    "ws://192.168.1.20:47321/ws",
    "ws://100.64.0.9:47321/ws",
    "wss://relay.example/ws",
  ]);
});

test("a relay link from cellular is not promoted once the phone is back on Wi-Fi, so it can return to LAN", () => {
  assert.deepEqual(urls(orderCandidates(all, { network: "wifi", last: { kind: "relay", network: "cellular" } })), urls(all));
});

test("on cellular a last LAN link is still dropped rather than promoted", () => {
  assert.deepEqual(urls(orderCandidates(all, { network: "cellular", last: { kind: "lan", url: endpoints.lan[0] } })), ["ws://100.64.0.9:47321/ws", "wss://relay.example/ws"]);
});

test("ordering never changes the candidates themselves or the list it was given", () => {
  const before = structuredClone(all);
  const ordered = orderCandidates(all, { network: "cellular", last: { kind: "relay" } });
  assert.deepEqual(all, before);
  assert.deepEqual(ordered[0], { kind: "relay", url: "wss://relay.example/ws", room: "room-order-0001", accessCode: undefined });
});
