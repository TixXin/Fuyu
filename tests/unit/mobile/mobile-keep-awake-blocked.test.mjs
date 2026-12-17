import assert from "node:assert/strict";
import { test } from "node:test";
import { applyKeepAwake, retryKeepAwakeOnGrants } from "../../../plugins/v3/official/mobile-bridge/src/keepAwakeBridge.ts";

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
