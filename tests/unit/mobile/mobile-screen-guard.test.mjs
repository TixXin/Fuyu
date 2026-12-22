import assert from "node:assert/strict";
import { test } from "node:test";
import { createScreenGuard } from "../../../src/mobile/src/core/screenGuard.ts";

function recorder({ failFirst = false } = {}) {
  const calls = [];
  let fail = failFirst;
  return {
    calls,
    apply: async (on) => {
      calls.push(on);
      if (fail) {
        fail = false;
        throw new Error("no activity");
      }
    },
  };
}

const settle = () => new Promise((resolve) => setImmediate(resolve));

test("the secure flag is on while any sensitive part is shown and off after the last one leaves", async () => {
  const { calls, apply } = recorder();
  const guard = createScreenGuard(apply);
  const page = guard.hold();
  const card = guard.hold();
  await Promise.all([page.ready, card.ready]);
  assert.deepEqual(calls, [true]);
  page.release();
  page.release();
  await settle();
  assert.deepEqual(calls, [true]);
  card.release();
  await settle();
  assert.deepEqual(calls, [true, false]);
});

test("ready resolves only after the flag is applied, so a dialog opened afterwards is covered too", async () => {
  let finish = () => undefined;
  let done = false;
  const guard = createScreenGuard(() => new Promise((resolve) => (finish = resolve)));
  const { ready } = guard.hold();
  void ready.then(() => (done = true));
  await settle();
  assert.equal(done, false);
  finish();
  await ready;
  assert.equal(done, true);
});

test("turning the setting off clears the flag at once and turning it on brings it back", async () => {
  const { calls, apply } = recorder();
  const guard = createScreenGuard(apply);
  guard.setEnabled(false);
  const page = guard.hold();
  await page.ready;
  assert.deepEqual(calls, []);
  guard.setEnabled(true);
  await settle();
  guard.setEnabled(false);
  await settle();
  assert.deepEqual(calls, [true, false]);
  page.release();
  await settle();
  assert.deepEqual(calls, [true, false]);
});

test("a failed native call does not block later changes", async () => {
  const { calls, apply } = recorder({ failFirst: true });
  const guard = createScreenGuard(apply);
  const page = guard.hold();
  await page.ready;
  page.release();
  await settle();
  assert.deepEqual(calls, [true, false]);
});
