import assert from "node:assert/strict";
import { test } from "node:test";
import { createIdentity, DesktopGateway, encodePairing } from "../../../packages/mobile-client/src/index.mjs";
import { startDirectServer } from "../../../packages/mobile-client/src/node/index.mjs";
import { loadPhone, secureStore } from "./phoneRuntime.mjs";

const { Connection, resumeLog } = await loadPhone();
const SAME_ID = "desk-replace-0001";

async function desk(t, name) {
  const identity = await createIdentity();
  const gateway = new DesktopGateway({ identity, desktop: { id: SAME_ID, name }, handlers: {
    "desktop.about": () => ({ name, protocol: 1, methods: [] }),
    "device.unpair": (_params, ctx) => {
      ctx.afterReply(() => ctx.gateway.revoke(ctx.deviceId));
      return {};
    },
  } });
  const server = startDirectServer({ gateway, desktopId: SAME_ID, host: "127.0.0.1" });
  const port = await server.ready;
  t.after(() => server.close());
  const endpoints = { lan: [`ws://127.0.0.1:${port}/ws`], tailscale: [], relay: null };
  const code = () => {
    const { token, expiresAt } = gateway.createPairingToken();
    return encodePairing({ desktop: { id: SAME_ID, publicKey: identity.publicKey, name }, endpoints, token, expiresAt });
  };
  return { identity, gateway, code };
}

async function pairedPhone(t, first) {
  secureStore.clear();
  resumeLog.clear();
  const phone = new Connection();
  await phone.load();
  t.after(() => phone.forget());
  assert.equal(await phone.pair(first.code()), true);
  return phone;
}

test("a pairing code for a paired computer id with another key is refused unless the person chose to replace it", async (t) => {
  const first = await desk(t, "Real Mac");
  const other = await desk(t, "Real Mac");
  const phone = await pairedPhone(t, first);
  const forgotten = [];
  phone.onForget((id) => forgotten.push(id));
  const code = other.code();

  assert.deepEqual(phone.replacementFor(code), { id: SAME_ID, name: "Real Mac" });
  assert.equal(phone.replacementFor(first.code()), null, "the same key is an ordinary re-pair");
  assert.equal(await phone.pair(code), false);
  assert.equal(phone.snapshot().error, "REPLACE_NEEDED");
  assert.equal(phone.snapshot().paired.desktop.publicKey, first.identity.publicKey, "the old computer is kept untouched");
  assert.deepEqual(forgotten, []);
  assert.deepEqual(other.gateway.listDevices(), []);

  assert.equal(await phone.pair(code, { replace: "desk-someone-else" }), false, "a replace for another id does not count");
  assert.deepEqual(forgotten, []);

  assert.equal(await phone.pair(code, { replace: SAME_ID }), true, `replace failed: ${phone.snapshot().error}`);
  assert.deepEqual(forgotten, [SAME_ID], "the old computer went through forget, which clears its outbox, attachments and cache");
  assert.equal(phone.snapshot().paired.desktop.publicKey, other.identity.publicKey);
  assert.deepEqual(phone.snapshot().computers.map((item) => item.id), [SAME_ID]);
  assert.deepEqual(first.gateway.listDevices(), [], "the old computer was asked to drop this phone");
});

test("R-4: replacing a computer waits for async forget cleanup before pairing the replacement", async (t) => {
  const first = await desk(t, "Old Mac");
  const other = await desk(t, "New Mac");
  const phone = await pairedPhone(t, first);
  const events = [];
  phone.onForget(async (id) => {
    events.push(`cleanup-start:${id}`);
    await new Promise((resolve) => setTimeout(resolve, 35));
    events.push(`cleanup-done:${id}`);
  });
  const origAuthorize = other.gateway.authorize.bind(other.gateway);
  other.gateway.authorize = (...args) => {
    events.push("new-pair-authorize");
    return origAuthorize(...args);
  };

  assert.equal(await phone.pair(other.code(), { replace: SAME_ID }), true);
  assert.deepEqual(events, [`cleanup-start:${SAME_ID}`, `cleanup-done:${SAME_ID}`, "new-pair-authorize"]);
});
