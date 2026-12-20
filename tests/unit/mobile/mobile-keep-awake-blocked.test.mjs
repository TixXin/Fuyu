import assert from "node:assert/strict";
import { test } from "node:test";
import { createIdentity } from "../../../packages/mobile-client/src/index.mjs";
import { applyKeepAwake, retryKeepAwakeOnGrants } from "../../../plugins/v3/official/mobile-bridge/src/keepAwakeBridge.ts";
import { startRuntime } from "../../../plugins/v3/official/mobile-bridge/src/runtime.ts";
import { SurfaceHub } from "../../../plugins/v3/official/mobile-bridge/src/surfaces.ts";

const refused = (code) => ({ setKeepAwake: async () => Promise.reject(Object.assign(new Error("no"), { code })) });

test("a refused keep-awake request is reported as blocked, and a later success clears it", async () => {
  const seen = [];
  assert.equal(await applyKeepAwake(refused("forbidden"), true, (blocked) => seen.push(blocked)), false);
  assert.equal(await applyKeepAwake(refused("permission-denied"), true, (blocked) => seen.push(blocked)), false);
  assert.equal(await applyKeepAwake({ setKeepAwake: async () => ({}) }, true, (blocked) => seen.push(blocked)), true);
  assert.deepEqual(seen, [true, true, false]);
});

test("other failures and switching off never claim a missing grant", async () => {
  const seen = [];
  assert.equal(await applyKeepAwake(refused("timeout"), true, (blocked) => seen.push(blocked)), false);
  assert.equal(await applyKeepAwake(refused("forbidden"), false, (blocked) => seen.push(blocked)), false);
  assert.deepEqual(seen, []);
});

test("a change of the computer's grants retries keep-awake only while it is blocked", () => {
  let listener = null;
  let off = 0;
  const system = { on: (_event, fn) => ((listener = fn), () => off++) };
  let blocked = true;
  let retries = 0;
  const stop = retryKeepAwakeOnGrants(system, () => blocked, () => retries++);
  listener({ kind: "levels" });
  listener({ kind: "grants" });
  assert.equal(retries, 1);
  blocked = false;
  listener({ kind: "grants" });
  assert.equal(retries, 1);
  stop();
  assert.equal(off, 1);
});

test("without a change source the retry hook does nothing", () => {
  assert.equal(typeof retryKeepAwakeOnGrants(null, () => true, () => undefined), "function");
});

test("runtime releases keep-awake if an in-flight activation resolves after stop", async () => {
  const calls = [];
  let finishActivate = null;
  let releasedAfterStop = null;
  const thirdCall = new Promise((resolve) => {
    releasedAfterStop = resolve;
  });
  const noopOn = () => () => undefined;
  const services = {
    agents: { sessions: async () => ({ sessions: [], others: [] }), on: noopOn },
    transcript: { tail: async () => ({ messages: [], nextCursor: null, hasMore: false }), toolOutput: async () => ({}), subscribe: async () => undefined, unsubscribe: async () => undefined, on: noopOn },
    control: { capabilities: async () => ({}), sendPrompt: async () => ({ accepted: true }), interrupt: async () => ({ stopped: true }) },
    approvals: { list: async () => ({ approvals: [], at: 0 }), decide: async () => ({ accepted: true }), permission: async () => ({ decideGrant: "deny-only" }), attend: async () => ({}), on: noopOn },
    todos: { list: async () => ({ todos: [] }), add: async () => ({}), update: async () => ({}), remove: async () => ({}), on: noopOn },
    system: {
      setKeepAwake: async ({ active }) => {
        calls.push(active);
        if (calls.length === 3) releasedAfterStop();
        if (active) {
          await new Promise((resolve) => {
            finishActivate = resolve;
          });
        }
        return {};
      },
    },
    appearance: { get: async () => ({ jellyfishStyle: "vector" }), on: noopOn },
  };
  const cfg = {
    enabled: true,
    desktopName: "Desk",
    port: 0,
    lan: false,
    discoverable: false,
    relayMode: "off",
    relayUrl: "",
    pushMode: "off",
    pushGatewayUrl: "",
    allowDesktopControl: false,
    keepAwake: true,
  };
  const runtime = await startRuntime({
    identity: await createIdentity(),
    desktopId: "desk-keepawake-stop",
    rooms: { active: () => ({ room: "r-1" }), retiring: () => [], rotate: async () => ({ room: "r-2" }), confirm: () => false, pruneExpired: () => false },
    devices: [],
    config: () => cfg,
    desktopName: () => "Desk",
    accessCode: null,
    services,
    hub: new SurfaceHub(),
    schedule: { setTimeout: () => 0, clearTimeout: () => undefined, setInterval: () => 0, clearInterval: () => undefined },
    saveDevices: () => undefined,
    askToPair: async () => false,
    changed: () => undefined,
  });
  runtime.gateway.sessions.set("link:phone-1", { deviceId: "phone-1", link: { id: "link", kind: "lan", shared: false }, channel: null, verified: true, seq: 1, data: new Map() });
  runtime.syncKeepAwake();
  assert.deepEqual(calls, [true]);
  await runtime.stop();
  assert.deepEqual(calls, [true, false]);
  finishActivate();
  await thirdCall;
  assert.deepEqual(calls, [true, false, false]);
});
