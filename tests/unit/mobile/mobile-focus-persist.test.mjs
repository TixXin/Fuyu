import assert from "node:assert/strict";
import { test } from "node:test";
import { createIdentity, DesktopGateway, encodePairing } from "../../../packages/mobile-client/src/index.mjs";
import { startDirectServer } from "../../../packages/mobile-client/src/node/index.mjs";
import { loadPhone, phoneNetwork, secureStore } from "./phoneRuntime.mjs";

const { Connection, resumeLog } = await loadPhone();
const { FOCUS_KEY, resolveInitialFocus } = await import("../../../src/mobile/src/core/pairStore.ts");

function sleep(ms) {
  return new Promise((resolve) => setTimeout(resolve, ms));
}

async function waitFor(check, timeoutMs = 5000) {
  const started = Date.now();
  while (!check()) {
    if (Date.now() - started > timeoutMs) throw new Error(`timed out after ${timeoutMs} ms`);
    await sleep(10);
  }
}

async function deskRig(t, id, name) {
  const identity = await createIdentity();
  const desktop = { id, name };
  const gateway = new DesktopGateway({
    identity,
    desktop,
    handlers: {
      "desktop.about": () => ({ name, protocol: 1, methods: [] }),
    },
  });
  const server = startDirectServer({ gateway, desktopId: id, host: "127.0.0.1" });
  const port = await server.ready;
  t.after(() => server.close());
  const code = () => {
    const { token, expiresAt } = gateway.createPairingToken();
    return encodePairing({ desktop: { id, publicKey: identity.publicKey, name }, endpoints: { lan: [`ws://127.0.0.1:${port}/ws`] }, token, expiresAt });
  };
  return { id, name, code };
}

test("resolveInitialFocus restores stored desktop id when present and falls back safely", () => {
  const list = [
    { desktop: { id: "mac-1", name: "Mac" }, endpoints: { lan: [], tailscale: [] }, pairedAt: 1, onboarded: true },
    { desktop: { id: "pc-2", name: "PC" }, endpoints: { lan: [], tailscale: [] }, pairedAt: 2, onboarded: true },
  ];
  assert.equal(resolveInitialFocus(list, "pc-2"), "pc-2");
  assert.equal(resolveInitialFocus(list, "removed-id"), "mac-1");
  assert.equal(resolveInitialFocus(list, null), "mac-1");
  assert.equal(resolveInitialFocus(list, 123), "mac-1");
  assert.equal(resolveInitialFocus([], "pc-2"), null);
});

test("Connection remembers the focused computer across restarts and clears it on unpair", async (t) => {
  secureStore.clear();
  resumeLog.clear();
  phoneNetwork.set("WIFI");
  const mac = await deskRig(t, "desk-focus-1", "Studio Mac");
  const pc = await deskRig(t, "desk-focus-2", "Work PC");

  const first = new Connection();
  await first.load();
  t.after(() => first.forget());
  assert.equal(await first.pair(mac.code()), true);
  assert.equal(await first.pair(pc.code()), true);
  assert.equal(first.snapshot().focusId, "desk-focus-1");

  first.focus("desk-focus-2");
  await waitFor(() => secureStore.get(FOCUS_KEY) === JSON.stringify("desk-focus-2"));

  first.enterDemo("zh");
  assert.equal(secureStore.get(FOCUS_KEY), JSON.stringify("desk-focus-2"));
  first.exitDemo();
  assert.equal(first.snapshot().focusId, "desk-focus-2");

  const second = new Connection();
  t.after(() => second.forget());
  await second.load();
  assert.equal(second.snapshot().focusId, "desk-focus-2");
  assert.equal(second.snapshot().paired?.desktop.name, "Work PC");

  await second.forget("desk-focus-2");
  assert.equal(second.snapshot().focusId, "desk-focus-1");
  assert.equal(secureStore.get(FOCUS_KEY), JSON.stringify("desk-focus-1"));

  await second.forget("desk-focus-1");
  assert.equal(second.snapshot().focusId, null);
  assert.equal(secureStore.has(FOCUS_KEY), false);
});
