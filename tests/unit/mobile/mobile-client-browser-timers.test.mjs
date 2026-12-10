import assert from "node:assert/strict";
import test from "node:test";
import { MobileClient } from "../../../packages/mobile-client/src/index.mjs";
import { RpcClient } from "../../../packages/mobile-client/src/rpc.mjs";

function browserTimers() {
  const calls = [];
  const schedule = function (run, ms) {
    if (this !== undefined) throw new TypeError("Illegal invocation");
    calls.push(ms);
    return calls.length;
  };
  const cancel = function () {
    if (this !== undefined) throw new TypeError("Illegal invocation");
  };
  return { schedule, cancel, calls };
}

test("rpc requests call the timer functions the way a browser allows", async () => {
  const { schedule, cancel, calls } = browserTimers();
  const rpc = new RpcClient({ send: async () => {}, schedule, cancel, timeoutMs: 1234 });
  const pending = rpc.request("ping");
  assert.deepEqual(calls, [1234]);
  rpc.failAll(new Error("stop"));
  pending.catch(() => {});
});

test("the handshake calls the timer functions the way a browser allows", async () => {
  const { schedule, cancel, calls } = browserTimers();
  const client = new MobileClient({ identity: null, deviceId: "phone-1", deviceName: "Phone", desktop: { id: "desk-1" }, schedule, cancel, handshakeTimeoutMs: 4321 });
  const ws = { send() {}, close() {}, onmessage: null, onclose: null };
  const shaking = client.handshake({ kind: "lan", url: "ws://lan/ws", ws });
  shaking.catch(() => {});
  assert.deepEqual(calls, [4321]);
  ws.onclose?.({ code: 1006 });
  await assert.rejects(shaking);
});
