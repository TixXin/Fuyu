import assert from "node:assert/strict";
import test from "node:test";
import { followNative } from "../../../src/desktop/ui/windows/island/followNative.ts";

function native() {
  const listening = Promise.withResolvers();
  const reading = Promise.withResolvers();
  const seen = { applied: [], failed: [], reads: 0, unlistened: 0 };
  let handler = null;
  const stop = followNative(
    (next) => {
      handler = next;
      return listening.promise;
    },
    () => {
      seen.reads += 1;
      return reading.promise;
    },
    (value) => seen.applied.push(value),
    (error) => seen.failed.push(error.message),
  );
  return {
    seen,
    stop,
    emit: (value) => handler(value),
    listen: async () => {
      listening.resolve(() => { seen.unlistened += 1; });
      await settle();
    },
    answer: async (value) => {
      reading.resolve(value);
      await settle();
    },
    fail: async (promise, message) => {
      ({ listening, reading })[promise].reject(new Error(message));
      await settle();
    },
  };
}

const settle = () => new Promise((resolve) => setImmediate(resolve));

test("an answer that was read before a change does not undo the change", async () => {
  const island = native();
  await island.listen();
  assert.equal(island.seen.reads, 1);
  island.emit("left");
  await island.answer(null);
  assert.deepEqual(island.seen.applied, ["left"]);
  island.emit("right");
  assert.deepEqual(island.seen.applied, ["left", "right"]);
});

test("a change heard before the subscription is confirmed also wins over the answer", async () => {
  const island = native();
  island.emit("left");
  await island.listen();
  await island.answer(null);
  assert.deepEqual(island.seen.applied, ["left"]);
});

test("without a change the answer counts, and later changes follow it", async () => {
  const island = native();
  await island.listen();
  await island.answer("left");
  island.emit(null);
  assert.deepEqual(island.seen.applied, ["left", null]);
  assert.deepEqual(island.seen.failed, []);
});

test("a failed read is reported once and changes are still followed", async () => {
  const island = native();
  await island.listen();
  await island.fail("reading", "no answer");
  island.emit("left");
  assert.deepEqual(island.seen.failed, ["no answer"]);
  assert.deepEqual(island.seen.applied, ["left"]);
  island.stop();
  assert.equal(island.seen.unlistened, 1);
});

test("a failed subscription is reported and nothing is read", async () => {
  const island = native();
  await island.fail("listening", "no events");
  assert.deepEqual(island.seen.failed, ["no events"]);
  assert.equal(island.seen.reads, 0);
});

test("after stopping, neither a change nor a late answer is applied", async () => {
  const island = native();
  await island.listen();
  island.stop();
  assert.equal(island.seen.unlistened, 1);
  island.emit("left");
  await island.answer("right");
  assert.deepEqual(island.seen.applied, []);
});

test("stopping before the subscription is confirmed ends it as soon as it is, without reading", async () => {
  const island = native();
  island.stop();
  await island.listen();
  assert.equal(island.seen.unlistened, 1);
  assert.equal(island.seen.reads, 0);
  assert.deepEqual(island.seen.applied, []);
});
