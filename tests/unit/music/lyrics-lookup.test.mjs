import assert from "node:assert/strict";
import test from "node:test";
import {
  createLyricsLookupController,
  LYRICS_RETRY_DELAYS_MS,
} from "../../../src/desktop/ui/features/media/lyrics/lyricsLookup.ts";

function deferred() {
  let resolve;
  let reject;
  const promise = new Promise((res, rej) => {
    resolve = res;
    reject = rej;
  });
  return { promise, resolve, reject };
}

function flushMicrotasks() {
  return new Promise((resolve) => setImmediate(resolve));
}

function fakeTimers() {
  let nextId = 1;
  const scheduled = [];
  const cleared = [];
  return {
    scheduled,
    cleared,
    pending() {
      return scheduled.filter((entry) => !entry.cleared && !entry.fired);
    },
    setTimer(callback, delayMs) {
      const id = nextId++;
      scheduled.push({ id, delayMs, callback, cleared: false, fired: false });
      return id;
    },
    clearTimer(id) {
      cleared.push(id);
      const entry = scheduled.find((item) => item.id === id);
      if (entry) entry.cleared = true;
    },
    fireNext() {
      const entry = scheduled.find((item) => !item.cleared && !item.fired);
      assert.ok(entry, "expected a pending timer to fire");
      entry.fired = true;
      entry.callback();
      return entry;
    },
  };
}

const SAMPLE_LRC = { lrc: "[00:01.00]故事的小黄花\n[00:05.00]从出生那年就飘着" };

test("confirmed no-lyrics result enters not-found without scheduling retries", async () => {
  const timers = fakeTimers();
  const states = [];
  const calls = [];
  const controller = createLyricsLookupController({
    lookup: async (query) => {
      calls.push(query);
      return query.title === "empty" ? { lrc: "not a timestamped lrc" } : null;
    },
    onState: (state) => states.push(state),
    setTimer: timers.setTimer,
    clearTimer: timers.clearTimer,
  });

  controller.start("k1", { title: "missing" });
  await flushMicrotasks();
  assert.equal(calls.length, 1);
  assert.equal(states.at(-1).status, "not-found");
  assert.equal(states.at(-1).lines, null);
  assert.equal(timers.scheduled.length, 0);

  controller.start("k2", { title: "empty" });
  await flushMicrotasks();
  assert.equal(calls.length, 2);
  assert.equal(states.at(-1).status, "not-found");
  assert.equal(timers.scheduled.length, 0);
});

test("transient errors retry with bounded backoff delays and recover on success", async () => {
  const timers = fakeTimers();
  const states = [];
  const errors = [];
  let attempt = 0;
  const controller = createLyricsLookupController({
    lookup: async () => {
      attempt += 1;
      if (attempt < 3) throw new Error(`transient-${attempt}`);
      return SAMPLE_LRC;
    },
    onState: (state) => states.push(state),
    onError: (error) => errors.push(error),
    setTimer: timers.setTimer,
    clearTimer: timers.clearTimer,
  });

  controller.start("song-a", { title: "晴天" });
  await flushMicrotasks();
  assert.equal(attempt, 1);
  assert.equal(errors.length, 1);
  assert.equal(states.at(-1).status, "retrying");
  assert.equal(states.at(-1).retryAttempt, 1);
  assert.deepEqual(timers.pending().map((t) => t.delayMs), [LYRICS_RETRY_DELAYS_MS[0]]);

  timers.fireNext();
  await flushMicrotasks();
  assert.equal(attempt, 2);
  assert.equal(errors.length, 2);
  assert.equal(states.at(-1).status, "retrying");
  assert.equal(states.at(-1).retryAttempt, 2);
  assert.deepEqual(timers.pending().map((t) => t.delayMs), [LYRICS_RETRY_DELAYS_MS[1]]);

  timers.fireNext();
  await flushMicrotasks();
  assert.equal(attempt, 3);
  assert.equal(states.at(-1).status, "ready");
  assert.equal(states.at(-1).lines.length, 2);
  assert.equal(timers.pending().length, 0);
});

test("retries stop at the configured cap and enter failed status", async () => {
  const timers = fakeTimers();
  const states = [];
  let attempts = 0;
  const controller = createLyricsLookupController({
    lookup: async () => {
      attempts += 1;
      throw new Error("offline");
    },
    onState: (state) => states.push(state),
    setTimer: timers.setTimer,
    clearTimer: timers.clearTimer,
  });

  controller.start("song-a", { title: "断网" });
  await flushMicrotasks();
  assert.equal(attempts, 1);
  assert.equal(states.at(-1).status, "retrying");

  for (const expectedDelay of LYRICS_RETRY_DELAYS_MS) {
    const fired = timers.fireNext();
    assert.equal(fired.delayMs, expectedDelay);
    await flushMicrotasks();
  }

  assert.equal(attempts, 1 + LYRICS_RETRY_DELAYS_MS.length);
  assert.equal(states.at(-1).status, "failed");
  assert.equal(timers.pending().length, 0);
});

test("track switch cancels pending retry timers and ignores late in-flight results", async () => {
  const timers = fakeTimers();
  const states = [];
  const requests = [];
  const controller = createLyricsLookupController({
    lookup: (query) => {
      const d = deferred();
      requests.push({ query, ...d });
      return d.promise;
    },
    onState: (state) => states.push(state),
    setTimer: timers.setTimer,
    clearTimer: timers.clearTimer,
  });

  controller.start("song-a", { title: "A" });
  requests[0].reject(new Error("timeout"));
  await flushMicrotasks();
  assert.equal(timers.pending().length, 1);
  const pendingTimerId = timers.pending()[0].id;

  controller.start("song-b", { title: "B" });
  assert.deepEqual(timers.cleared, [pendingTimerId]);
  assert.equal(timers.pending().length, 0);

  controller.start("song-c", { title: "C" });
  requests[1].resolve(SAMPLE_LRC);
  await flushMicrotasks();
  assert.equal(states.at(-1).key, "song-c");
  assert.equal(states.at(-1).status, "loading");

  requests[2].resolve(SAMPLE_LRC);
  await flushMicrotasks();
  assert.equal(states.at(-1).key, "song-c");
  assert.equal(states.at(-1).status, "ready");

  const staleFirst = deferred();
  const activeSecond = deferred();
  const controller2 = createLyricsLookupController({
    lookup: (query) => (query.title === "D" ? staleFirst.promise : activeSecond.promise),
    onState: (state) => states.push(state),
    setTimer: timers.setTimer,
    clearTimer: timers.clearTimer,
  });
  controller2.start("song-d", { title: "D" });
  controller2.start("song-e", { title: "E" });
  staleFirst.reject(new Error("late failure"));
  await flushMicrotasks();
  assert.equal(timers.pending().length, 0);
  assert.equal(states.at(-1).key, "song-e");
  assert.equal(states.at(-1).status, "loading");
});

test("dispose clears pending timers and suppresses late state updates", async () => {
  const timers = fakeTimers();
  const states = [];
  const pending = deferred();
  let calls = 0;
  const controller = createLyricsLookupController({
    lookup: () => {
      calls += 1;
      return calls === 1 ? Promise.reject(new Error("boom")) : pending.promise;
    },
    onState: (state) => states.push(state),
    setTimer: timers.setTimer,
    clearTimer: timers.clearTimer,
  });

  controller.start("song-a", { title: "A" });
  await flushMicrotasks();
  assert.equal(timers.pending().length, 1);
  const timerId = timers.pending()[0].id;

  controller.dispose();
  assert.deepEqual(timers.cleared, [timerId]);
  assert.equal(controller.retry(), false);

  const countBefore = states.length;
  const inflight = deferred();
  const c2 = createLyricsLookupController({
    lookup: () => inflight.promise,
    onState: (state) => states.push(state),
    setTimer: timers.setTimer,
    clearTimer: timers.clearTimer,
  });
  c2.start("song-b", { title: "B" });
  const afterStart = states.length;
  c2.dispose();
  inflight.resolve(SAMPLE_LRC);
  await flushMicrotasks();
  assert.equal(states.length, afterStart);
  assert.ok(afterStart > countBefore);
});

test("manual retry cancels pending timer, resets retry budget, and supersedes in-flight lookup", async () => {
  const timers = fakeTimers();
  const states = [];
  const requests = [];
  const controller = createLyricsLookupController({
    lookup: (query) => {
      const d = deferred();
      requests.push({ query, ...d });
      return d.promise;
    },
    onState: (state) => states.push(state),
    setTimer: timers.setTimer,
    clearTimer: timers.clearTimer,
  });

  assert.equal(controller.retry(), false);

  controller.start("song-a", { title: "A" });
  requests[0].reject(new Error("first-fail"));
  await flushMicrotasks();
  assert.equal(timers.pending().length, 1);
  const timerId = timers.pending()[0].id;

  assert.equal(controller.retry(), true);
  assert.deepEqual(timers.cleared, [timerId]);
  assert.equal(timers.pending().length, 0);
  assert.equal(requests.length, 2);
  assert.equal(states.at(-1).status, "loading");
  assert.equal(states.at(-1).manual, true);
  assert.equal(states.at(-1).retryAttempt, 0);

  assert.equal(controller.retry(), true);
  assert.equal(requests.length, 3);
  requests[1].reject(new Error("superseded-fail"));
  await flushMicrotasks();
  assert.equal(timers.pending().length, 0);
  assert.equal(states.at(-1).status, "loading");

  requests[2].resolve(SAMPLE_LRC);
  await flushMicrotasks();
  assert.equal(states.at(-1).status, "ready");
  assert.equal(states.at(-1).lines[0].text, "故事的小黄花");

  controller.cancel();
  assert.equal(states.at(-1).status, "idle");
  assert.equal(controller.retry(), false);
});
