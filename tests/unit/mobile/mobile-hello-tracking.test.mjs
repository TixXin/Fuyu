import assert from "node:assert/strict";
import { test } from "node:test";
import { createIdentity, DesktopGateway } from "../../../packages/mobile-client/src/index.mjs";

async function setup() {
  const identity = await createIdentity();
  return new DesktopGateway({ identity, desktop: { id: "desk-hello", name: "Desk" }, handlers: {} });
}

test("handleHello tracks the link before the handshake starts and stops tracking when it ends", async () => {
  const gateway = await setup();
  let seenAtStart = null;
  let release = () => undefined;
  gateway.acceptHelloOn = async (link) => {
    seenAtStart = gateway.hasHelloInFlight(link.id);
    await new Promise((resolve) => (release = resolve));
  };
  const link = { id: "relay:pair:room-1" };
  const pending = gateway.handleHello(link, {});
  assert.equal(gateway.hasHelloInFlight(link.id), true);
  release();
  await pending;
  assert.equal(seenAtStart, true, "the handshake started before the link was tracked");
  assert.equal(gateway.hasHelloInFlight(link.id), false);
});

test("handleHello stops tracking when the handshake throws", async () => {
  const gateway = await setup();
  gateway.acceptHelloOn = async () => {
    throw new Error("boom");
  };
  const link = { id: "relay:pair:room-2" };
  await assert.rejects(gateway.handleHello(link, {}), /boom/);
  assert.equal(gateway.hasHelloInFlight(link.id), false);
});
