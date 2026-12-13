import assert from "node:assert/strict";
import { mkdtempSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import test from "node:test";
import { DEFAULT_CONFIG, normalizeConfig, pushGatewayOf, relayActive, relayUrlOf } from "../../../plugins/v3/official/mobile-bridge/src/model.ts";
import { readConfig } from "../../../plugins/v3/official/mobile-bridge/src/store.ts";

const HOSTED = "wss://relay.official.test/ws";

test("with no official address the defaults and the push gateway behave exactly as before", () => {
  assert.equal(DEFAULT_CONFIG.relayMode, "off");
  assert.equal(DEFAULT_CONFIG.pushMode, "custom");
  assert.equal(relayActive({ ...DEFAULT_CONFIG, relayMode: "hosted" }), false);
  assert.equal(pushGatewayOf({ ...DEFAULT_CONFIG, pushGatewayUrl: "https://mine.example" }), "https://mine.example");
  assert.equal(pushGatewayOf({ ...DEFAULT_CONFIG, pushMode: "off", pushGatewayUrl: "https://mine.example" }), "https://mine.example");
});

test("once the official address is set, hosted picks it and custom and off still work", () => {
  const hosted = normalizeConfig({ relayMode: "hosted", pushMode: "hosted" });
  assert.equal(relayUrlOf(hosted, HOSTED), HOSTED);
  assert.equal(relayActive(hosted, HOSTED), true);
  assert.equal(pushGatewayOf(hosted, HOSTED), "https://relay.official.test");
  const own = normalizeConfig({ relayMode: "custom", relayUrl: "wss://mine.example/ws", pushMode: "custom", pushGatewayUrl: "https://mine.example" });
  assert.equal(relayUrlOf(own, HOSTED), "wss://mine.example/ws");
  assert.equal(pushGatewayOf(own, HOSTED), "https://mine.example");
  const off = normalizeConfig({ relayMode: "off", pushMode: "off", pushGatewayUrl: "https://mine.example" });
  assert.equal(relayActive(off, HOSTED), false);
  assert.equal(pushGatewayOf(off, HOSTED), "");
});

test("an old config file keeps its meaning: a push gateway becomes custom, none becomes off, nothing turns hosted on by itself", () => {
  const dir = mkdtempSync(join(tmpdir(), "fuyu-bridge-"));
  try {
    writeFileSync(join(dir, "config.json"), JSON.stringify({ enabled: true, relayMode: "custom", relayUrl: "wss://mine.example/ws", pushGatewayUrl: "https://mine.example" }));
    assert.equal(readConfig(dir).pushMode, "custom");
    writeFileSync(join(dir, "config.json"), JSON.stringify({ enabled: true, relayMode: "off", pushGatewayUrl: "" }));
    const config = readConfig(dir);
    assert.equal(config.relayMode, "off");
    assert.equal(config.pushMode, "custom");
    assert.equal(pushGatewayOf(config, HOSTED), "");
  } finally {
    rmSync(dir, { recursive: true, force: true });
  }
});
