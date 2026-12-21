import assert from "node:assert/strict";
import { test } from "node:test";
import { createIdentity, DesktopGateway, HandshakeError, MobileClient } from "../src/index.mjs";
import { startDirectServer } from "../src/node/index.mjs";
import { waitFor } from "./helpers.mjs";

const BUSY_MACHINE = { timeoutMs: 10_000 };
const yes = () => true;

async function rig(t, onPairRequest, extra = {}) {
  const identity = await createIdentity();
  const gateway = new DesktopGateway({
    identity,
    desktop: { id: "desk-req-backoff", name: "Mac" },
    handlers: {},
    welcome: () => ({ endpoints: { lan: ["ws://192.168.1.9:47821/ws"] } }),
    onPairRequest,
    ...extra,
  });
  const server = startDirectServer({ gateway, desktopId: "desk-req-backoff", host: "127.0.0.1" });
  t.after(() => server.close());
  const port = await server.ready;
  return {
    gateway,
    desktop: { id: "desk-req-backoff", publicKey: identity.publicKey },
    candidates: [{ kind: "lan", url: `ws://127.0.0.1:${port}/ws` }],
  };
}

async function phone(desktop, deviceId) {
  return new MobileClient({ identity: await createIdentity(), deviceId, deviceName: "iPhone", desktop });
}

test("a phone that cancels on its own does not trigger computer-denial cooldown, while global draw limits still apply", async (t) => {
  let prompts = 0;
  const { gateway, desktop, candidates } = await rig(
    t,
    (request) => {
      prompts++;
      return new Promise((resolve) => request.signal.addEventListener("abort", () => resolve(false), { once: true }));
    },
    { pairBackoffMs: [300_000] },
  );
  for (let i = 0; i < 3; i += 1) {
    const client = await phone(desktop, "phone-canceller-01");
    await assert.rejects(
      client.connect(candidates, { pairRequest: true, confirmCode: () => false }),
      (error) => error instanceof HandshakeError && error.message === "cancelled",
    );
    await waitFor(() => gateway.pairRequest === null, BUSY_MACHINE);
  }
  assert.equal(prompts, 3, "cancelling from the phone never locks out the next attempt with denial backoff");

  for (let i = 0; i < 2; i += 1) {
    const client = await phone(desktop, "phone-canceller-01");
    await assert.rejects(client.connect(candidates, { pairRequest: true, confirmCode: () => false }));
    await waitFor(() => gateway.pairRequest === null, BUSY_MACHINE);
  }
  const sixth = await phone(desktop, "phone-canceller-01");
  await assert.rejects(
    sixth.connect(candidates, { pairRequest: true, confirmCode: yes }),
    (error) => error.code === "DENIED" && error.message === "rate-limited",
  );
  assert.equal(prompts, 5, "the global per-minute draw cap still stops repeated cancels");
});

test("after a computer refusal, retries during cooldown hear rate-limited instead of rejected", async (t) => {
  const { desktop, candidates } = await rig(t, () => false, { pairBackoffMs: [300_000] });
  const first = await phone(desktop, "phone-denied-01");
  await assert.rejects(
    first.connect(candidates, { pairRequest: true, confirmCode: yes }),
    (error) => error instanceof HandshakeError && error.code === "DENIED" && error.message === "rejected",
  );
  const second = await phone(desktop, "phone-denied-01");
  await assert.rejects(
    second.connect(candidates, { pairRequest: true, confirmCode: yes }),
    (error) => error instanceof HandshakeError && error.code === "DENIED" && error.message === "rate-limited",
  );
});
