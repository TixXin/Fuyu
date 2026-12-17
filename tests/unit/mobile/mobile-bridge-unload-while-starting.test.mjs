import assert from "node:assert/strict";
import { createServer } from "node:net";
import { test } from "node:test";
import { setupBridge } from "./bridgeHarness.mjs";

function freePort() {
  return new Promise((resolve) => {
    const server = createServer();
    server.listen(0, "127.0.0.1", () => {
      const { port } = server.address();
      server.close(() => resolve(port));
    });
  });
}

function canListen(port) {
  return new Promise((resolve) => {
    const server = createServer();
    server.once("error", () => resolve(false));
    server.listen(port, "0.0.0.0", () => server.close(() => resolve(true)));
  });
}

test("a bridge that is unloaded while it is still starting does not keep its port", async () => {
  const port = await freePort();
  const env = await setupBridge("unload-while-starting", { config: { configVersion: 1, enabled: true, port, lan: true, discoverable: false, relayMode: "off" }, secretDelayMs: 150 });
  await env.host.stop();
  const deadline = Date.now() + 3000;
  while (Date.now() < deadline) {
    assert.equal(await canListen(port), true, "the unloaded bridge started listening on its port");
    await new Promise((resolve) => setTimeout(resolve, 100));
  }
  await env.relay.close();
  env.rust.close();
});
