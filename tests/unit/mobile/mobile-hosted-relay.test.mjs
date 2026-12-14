import assert from "node:assert/strict";
import test from "node:test";
import { OFFICIAL_RELAY_URL, hostedAvailable, hostedPushGateway, hostedRelayUrl } from "../../../packages/mobile-client/src/hostedRelay.mjs";

test("the official address ships empty so nothing about hosting shows up", () => {
  assert.equal(OFFICIAL_RELAY_URL, "");
  assert.equal(hostedAvailable(), false);
  assert.equal(hostedRelayUrl(), "");
  assert.equal(hostedPushGateway(), "");
});

test("an official address becomes a wss relay address and an https push gateway", () => {
  assert.equal(hostedRelayUrl("wss://relay.official.test/ws"), "wss://relay.official.test/ws");
  assert.equal(hostedRelayUrl("https://relay.official.test"), "wss://relay.official.test/ws");
  assert.equal(hostedPushGateway("wss://relay.official.test/ws"), "https://relay.official.test");
  assert.equal(hostedPushGateway("https://relay.official.test/fuyu/ws"), "https://relay.official.test/fuyu");
});

test("insecure, decorated or broken official addresses count as not set", () => {
  for (const bad of ["ws://relay.official.test/ws", "http://relay.official.test", "wss://u:p@relay.official.test/ws", "wss://relay.official.test/ws?a=1", "wss://relay.official.test/ws#x", "nonsense", "  "]) {
    assert.equal(hostedAvailable(bad), false, bad);
  }
});
