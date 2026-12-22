import assert from "node:assert/strict";
import { test } from "node:test";
import { heartbeatPace, IDLE_HEARTBEAT_PACE, WorkerStall } from "../src/host/worker-stall.mjs";

const HEARTBEAT = 250;
const HANG = 4500;

function watch({ everyMs = HEARTBEAT, cpuShare = 0, forMs, beats = () => 7 }) {
  const stall = new WorkerStall({ heartbeatMs: HEARTBEAT, hangTimeoutMs: HANG });
  stall.reset(0, 7);
  for (let now = everyMs; now <= forMs; now += everyMs) {
    const verdict = stall.check(now, beats(now));
    if (verdict) return { verdict, now };
    if (stall.wantsCpu()) stall.cpu(now * cpuShare);
  }
  return null;
}

test("a worker that spins is caught at the hang timeout", () => {
  assert.deepEqual(watch({ cpuShare: 1, forMs: 60_000 }), { verdict: "spin", now: HANG });
});

test("a worker that spins while the machine is busy is caught once it has used the CPU", () => {
  const caught = watch({ cpuShare: 0.2, forMs: 60_000 });
  assert.equal(caught?.verdict, "spin");
  assert.ok(caught.now > 13_000 && caught.now < 16_000, `caught at ${caught.now}`);
});

test("a worker stuck without using CPU counts as blocked, not as spinning, and much later", () => {
  assert.deepEqual(watch({ forMs: 60_000 }), { verdict: "blocked", now: 4 * HANG });
});

test("time in which the watchdog itself did not run is not held against the worker", () => {
  assert.equal(watch({ everyMs: 5000, forMs: 600_000 }), null, "when the checks themselves come late the machine is busy, and silence proves nothing");
  assert.equal(watch({ everyMs: 5000, forMs: 600_000, cpuShare: 0.2 })?.verdict, "spin", "used CPU still does");
  assert.equal(watch({ everyMs: 4600, forMs: 4600 }), null, "one late check right after a stall of the whole process proves nothing");
});

test("a beat clears everything that was counted", () => {
  assert.equal(watch({ forMs: 60_000, cpuShare: 1, beats: (now) => Math.floor(now / 4000) }), null);
});

test("while the user is idle the heartbeat slows down and the stall limits stretch with it", () => {
  assert.equal(heartbeatPace({ mode: "normal", active: true }), 1);
  assert.equal(heartbeatPace(null), 1, "no policy yet means full speed");
  assert.equal(heartbeatPace({ mode: "normal", active: false }), IDLE_HEARTBEAT_PACE);
  const stall = new WorkerStall({ heartbeatMs: HEARTBEAT, hangTimeoutMs: HANG });
  stall.retime({ heartbeatMs: HEARTBEAT * IDLE_HEARTBEAT_PACE, hangTimeoutMs: HANG * IDLE_HEARTBEAT_PACE });
  stall.reset(0, 7);
  const every = HEARTBEAT * IDLE_HEARTBEAT_PACE;
  let caught = null;
  for (let now = every; now <= 600_000 && !caught; now += every) {
    const verdict = stall.check(now, 7);
    if (verdict) caught = { verdict, now };
  }
  assert.deepEqual(caught, { verdict: "blocked", now: 4 * HANG * IDLE_HEARTBEAT_PACE });
});

test("coming back from idle starts a fresh count, so silence allowed while idle is not a stall now", () => {
  const stall = new WorkerStall({ heartbeatMs: HEARTBEAT * IDLE_HEARTBEAT_PACE, hangTimeoutMs: HANG * IDLE_HEARTBEAT_PACE });
  stall.reset(0, 7);
  for (let now = 1000; now <= 10_000; now += 1000) {
    assert.equal(stall.check(now, 7), null);
    stall.cpu(now);
  }
  stall.retime({ heartbeatMs: HEARTBEAT, hangTimeoutMs: HANG });
  let caught = null;
  for (let now = 10_000 + HEARTBEAT; now <= 60_000 && !caught; now += HEARTBEAT) {
    const verdict = stall.check(now, 7);
    if (verdict) caught = { verdict, now };
    else if (stall.wantsCpu()) stall.cpu(now);
  }
  assert.deepEqual(caught, { verdict: "spin", now: 10_000 + HANG }, "a real spin is still caught one full limit later");
});
