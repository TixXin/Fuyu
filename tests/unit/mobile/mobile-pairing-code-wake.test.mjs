import assert from "node:assert/strict";
import { test } from "node:test";
import { candidatesFor, createIdentity, decodePairing, encodePairing, MobileClient } from "../../../packages/mobile-client/src/index.mjs";
import { wakeTargets } from "../../../packages/mobile-client/src/node/index.mjs";
import { setupBridge, until } from "./bridgeHarness.mjs";

test("the pairing code carries no network card address, and the same addresses still reach the phone through the encrypted welcome", async () => {
  const targets = wakeTargets();
  assert.ok(targets.length > 0, "this test needs a machine with a private network card");
  const env = await setupBridge("wake");
  try {
    const relayUrl = `ws://127.0.0.1:${env.relayPort}/ws`;
    const started = await env.call("setConfig", { enabled: true, lan: false, discoverable: false, relayMode: "custom", relayUrl });
    assert.equal(started.running, true);
    assert.ok(await until(async () => (await env.call("state")).relay?.state === "online"));

    const code = (await env.call("startPairing")).pairing.code;
    const body = JSON.parse(Buffer.from(code.slice("fuyu-pair:1:".length), "base64url").toString("utf8"));
    assert.equal("wk" in body, false, "the plain pairing code must not list the computer's network cards");
    const decoded = decodePairing(code);
    assert.deepEqual(decoded.wake ?? [], []);

    const client = new MobileClient({ identity: await createIdentity(), deviceId: "phone-wake", deviceName: "Phone", desktop: decoded.desktop });
    try {
      const result = await client.connect(candidatesFor(decoded.endpoints), { pairingToken: decoded.token });
      assert.deepEqual(result.welcome.wake, targets);
    } finally {
      client.close();
    }
  } finally {
    await env.stop();
  }
});

test("an older pairing code that still carries wk is read as before", () => {
  const wake = [{ mac: "AA:BB:CC:DD:EE:FF", broadcast: "192.168.1.255" }];
  const code = encodePairing({ desktop: { id: "desk-old-12345", publicKey: "pk", name: "Mac" }, endpoints: { lan: ["ws://192.168.1.2:1/ws"], tailscale: [], relay: null }, token: "tk", expiresAt: Date.now() + 60_000, wake });
  assert.deepEqual(decodePairing(code).wake, wake);
});
