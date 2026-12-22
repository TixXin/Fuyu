import assert from "node:assert/strict";
import { test } from "node:test";
import { createHistoryClearing } from "../../../src/desktop/ui/features/screenshot/historyClearing.ts";

const settle = () => new Promise((resolve) => setImmediate(resolve));

function fake() {
  const lists = [];
  const files = new Set(["a", "b"]);
  const seen = { asking: false, failed: false };
  const clearing = createHistoryClearing({
    list: () => {
      const items = [...files].map((path) => ({ path }));
      return new Promise((resolve) => lists.push(() => resolve(items)));
    },
    remove: async (path) => {
      if (!files.delete(path)) throw new Error("gone");
    },
    ask: (asking) => (seen.asking = asking),
    fail: (failed) => (seen.failed = failed),
  });
  const answer = async () => {
    await settle();
    while (lists.length) {
      lists.shift()();
      await settle();
    }
  };
  return { clearing, seen, lists, files, answer };
}

test("a late history answer does not bring back a confirm bar the user has closed", async () => {
  for (const close of ["keep", "clear"]) {
    const { clearing, seen, lists, answer } = fake();
    clearing.chose(0);
    clearing.chose(7);
    clearing.chose(0);
    await settle();
    lists.pop()();
    await settle();
    assert.equal(seen.asking, true);
    clearing[close]();
    await answer();
    assert.equal(seen.asking, false, close);
  }
});

test("deleting the history again while it is being deleted does not report a failure", async () => {
  const { clearing, seen, files, answer } = fake();
  clearing.clear();
  clearing.chose(7);
  clearing.chose(0);
  clearing.clear();
  await answer();
  assert.equal(files.size, 0);
  assert.equal(seen.failed, false);
  assert.equal(seen.asking, false);
});

test("an earlier delete that fails after the user switched away and back does not raise a stale error", async () => {
  const lists = [];
  const seen = { asking: false, failed: false };
  const clearing = createHistoryClearing({
    list: () => new Promise((resolve) => lists.push(() => resolve([{ path: "locked" }]))),
    remove: async () => {
      throw new Error("busy");
    },
    ask: (asking) => (seen.asking = asking),
    fail: (failed) => (seen.failed = failed),
  });
  clearing.chose(0);
  await settle();
  lists.shift()();
  await settle();
  clearing.clear();
  await settle();
  clearing.chose(7);
  clearing.chose(0);
  while (lists.length) {
    lists.shift()();
    await settle();
  }
  assert.equal(seen.failed, false);
  assert.equal(seen.asking, true);
});

function failing() {
  const lists = [];
  const seen = { asking: false, failed: false };
  const clearing = createHistoryClearing({
    list: () => new Promise((resolve) => lists.push(() => resolve([{ path: "locked" }]))),
    remove: async () => {
      throw new Error("busy");
    },
    ask: (asking) => (seen.asking = asking),
    fail: (failed) => (seen.failed = failed),
  });
  const next = async () => {
    await settle();
    lists.shift()();
    await settle();
  };
  return { clearing, seen, next };
}

test("a delete that fails after the user moved on to keeping history is still reported", async () => {
  const { clearing, seen, next } = failing();
  clearing.clear();
  clearing.chose(7);
  await next();
  assert.deepEqual(seen, { asking: false, failed: true });
  clearing.chose(30);
  assert.equal(seen.failed, false, "choosing again closes the message");
});

test("a failure held back for the next question is reported when the user leaves before the question shows", async () => {
  const { clearing, seen, next } = failing();
  clearing.clear();
  clearing.chose(0);
  await next();
  assert.deepEqual(seen, { asking: false, failed: false });
  clearing.chose(7);
  assert.equal(seen.failed, true);
  await next();
  assert.deepEqual(seen, { asking: false, failed: true });
});
