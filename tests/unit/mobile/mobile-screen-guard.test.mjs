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

test("after a failed native call the next sensitive part tries again instead of counting as covered", async () => {
  const { calls, apply } = recorder({ failFirst: true });
  const guard = createScreenGuard(apply, () => () => undefined);
  const page = guard.hold();
  assert.equal(await page.ready, false);
  assert.equal(guard.state(), "failed");
  const sheet = guard.hold();
  assert.equal(await sheet.ready, true);
  assert.equal(guard.state(), "ready");
  assert.deepEqual(calls, [true, true]);
});

test("a failed native call is retried while a sensitive part is still shown, and turning the setting off unblocks it", async () => {
  const waiting = [];
  let works = false;
  const guard = createScreenGuard(async () => {
    if (!works) throw new Error("no activity");
  }, (run) => {
    waiting.push(run);
    return () => waiting.splice(waiting.indexOf(run), 1);
  });
  const page = guard.hold();
  assert.equal(await page.ready, false);
  assert.equal(waiting.length, 1);
  guard.setEnabled(false);
  assert.equal(guard.state(), "ready");
  assert.equal(waiting.length, 0);
  guard.setEnabled(true);
  await settle();
  assert.equal(guard.state(), "failed");
  works = true;
  waiting.shift()();
  await settle();
  assert.equal(guard.state(), "ready");
});
