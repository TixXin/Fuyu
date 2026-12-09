import assert from "node:assert/strict";
import { EventEmitter } from "node:events";
import { existsSync, mkdirSync, mkdtempSync, readFileSync, rmSync, utimesSync, writeFileSync } from "node:fs";
import os from "node:os";
import path from "node:path";
import { test } from "node:test";
import { formatElapsed } from "../../../scripts/mq/verify.mjs";
import { releaseOnExit, takeVerifyLock, verifyLockFile, verifyWaitersDir, waitForVerifyLock } from "../../../scripts/mq/verifyLock.mjs";

const SHA = "a".repeat(40);
const NEXT = "b".repeat(40);
const holderOf = (file) => JSON.parse(readFileSync(file, "utf8"));

const withLock = async (fn) => {
  const dir = mkdtempSync(path.join(os.tmpdir(), "verify-lock-"));
  try {
    await fn(verifyLockFile(dir));
  } finally {
    rmSync(dir, { recursive: true, force: true });
  }
};

function fakeProcess() {
  const proc = new EventEmitter();
  proc.exit = (code) => {
    proc.exitCode = code;
    proc.emit("exit", code);
  };
  return proc;
}

test("a second verify queues behind a live one, says who holds the directory, and starts only after it is released", () => withLock(async (file) => {
  const first = takeVerifyLock({ file, sha: SHA, pid: 10, isAlive: () => true, now: () => 0 });
  assert.equal(first.ok, true);
  assert.deepEqual(holderOf(file), { pid: 10, sha: SHA, since: 0 });
  let clock = 60_000;
  let polls = 0;
  const lines = [];
  const sleep = async (ms) => {
    assert.equal(holderOf(file).pid, 10, "the waiting verify leaves the running one's lock alone");
    clock += ms;
    polls += 1;
    if (polls === 8) first.release();
  };
  const release = await waitForVerifyLock({ file, sha: NEXT, pid: 11, isAlive: () => true, now: () => clock, elapsed: formatElapsed, log: (line) => lines.push(line), sleep });
  assert.equal(polls, 8, "it does not start before the first verify lets go");
  assert.equal(lines.length, 3);
  assert.match(lines[0], /pid 10 在验 aaaaaaaaa，跑了 1分00秒/);
  assert.ok(lines[0].includes(file), "the note names the lock file");
  assert.match(lines[1], /排队 30秒 · pid 10 在验 aaaaaaaaa，跑了 1分30秒/);
  assert.match(lines[2], /排了 40秒/);
  assert.deepEqual(holderOf(file), { pid: 11, sha: NEXT, since: 100_000 });
  release();
  assert.equal(existsSync(file), false);
}));

test("a verify that finds the lock free starts at once without a queue note", () => withLock(async (file) => {
  const lines = [];
  const release = await waitForVerifyLock({ file, sha: SHA, elapsed: formatElapsed, log: (line) => lines.push(line), sleep: () => assert.fail("no waiting") });
  assert.deepEqual(lines, []);
  assert.equal(holderOf(file).pid, process.pid);
  assert.equal(takeVerifyLock({ file, sha: NEXT, pid: process.pid + 1 }).ok, false, "this live process holds it");
  release();
  assert.equal(existsSync(file), false);
}));

test("a lock left by a verify that died is taken over", () => withLock((file) => {
  writeFileSync(file, JSON.stringify({ pid: 999999, sha: SHA, since: 0 }));
  const taken = takeVerifyLock({ file, sha: NEXT, pid: 12, isAlive: () => false, now: () => 5 });
  assert.equal(taken.ok, true);
  assert.deepEqual(holderOf(file), { pid: 12, sha: NEXT, since: 5 });
  assert.equal(existsSync(`${file}.takeover`), false);
}));

test("a lock file that cannot be read counts as held while fresh and as stale once it has sat there", () => withLock((file) => {
  writeFileSync(file, "");
  assert.deepEqual(takeVerifyLock({ file, sha: SHA, pid: 13 }), { ok: false, holder: null });
  const old = new Date(Date.now() - 60_000);
  utimesSync(file, old, old);
  assert.equal(takeVerifyLock({ file, sha: SHA, pid: 13 }).ok, true);
  assert.equal(holderOf(file).pid, 13);
}));

test("releasing leaves a lock that now belongs to another verify", () => withLock((file) => {
  const mine = takeVerifyLock({ file, sha: SHA, pid: 14, isAlive: () => true, now: () => 1 });
  writeFileSync(file, JSON.stringify({ pid: 15, sha: NEXT, since: 2 }));
  mine.release();
  assert.equal(holderOf(file).pid, 15);
}));

test("the lock is released when the verify is interrupted, and once when it ends by itself", () => withLock((file) => {
  for (const [signal, code] of [["SIGINT", 130], ["SIGTERM", 143]]) {
    const proc = fakeProcess();
    releaseOnExit(takeVerifyLock({ file, sha: SHA, pid: 16, isAlive: () => true }).release, proc);
    assert.equal(existsSync(file), true);
    proc.emit(signal);
    assert.equal(proc.exitCode, code);
    assert.equal(existsSync(file), false, `${signal} frees the lock`);
  }
  const proc = fakeProcess();
  const unlock = releaseOnExit(takeVerifyLock({ file, sha: SHA, pid: 16, isAlive: () => true }).release, proc);
  unlock();
  assert.equal(existsSync(file), false);
  assert.deepEqual(["exit", "SIGHUP", "SIGINT", "SIGTERM"].map((name) => proc.listenerCount(name)), [0, 0, 0, 0]);
  const next = takeVerifyLock({ file, sha: NEXT, pid: 17, isAlive: () => true });
  proc.exit(0);
  assert.equal(next.ok && existsSync(file), true, "a finished verify does not free the next one's lock on exit");
}));

test("a queued verify releases the lock and returns null when shouldSkip hits right after waking (F76)", () => withLock(async (file) => {
  const first = takeVerifyLock({ file, sha: NEXT, pid: 20, isAlive: () => true, now: () => 0 });
  assert.equal(first.ok, true);
  let covered = false;
  let polls = 0;
  const lines = [];
  const release = await waitForVerifyLock({
    file,
    sha: SHA,
    pid: 21,
    isAlive: () => true,
    now: () => polls * 5_000,
    elapsed: formatElapsed,
    log: (line) => lines.push(line),
    shouldSkip: () => (covered ? "[verify] aaaaaaaaa 已被 bbbbbbbbb 覆盖，跳过" : null),
    sleep: async () => {
      polls += 1;
      if (polls === 2) {
        covered = true;
        first.release();
      }
    },
  });
  assert.equal(release, null);
  assert.equal(existsSync(file), false, "lock is released immediately when skipped after acquiring");
  assert.match(lines.at(-1), /已被 bbbbbbbbb 覆盖/);
}));

test("a queued verify exits without waiting for the lock if shouldSkip becomes true while another process still holds it (F76)", () => withLock(async (file) => {
  const first = takeVerifyLock({ file, sha: NEXT, pid: 30, isAlive: () => true, now: () => 0 });
  assert.equal(first.ok, true);
  let covered = false;
  let polls = 0;
  const lines = [];
  const release = await waitForVerifyLock({
    file,
    sha: SHA,
    pid: 31,
    isAlive: () => true,
    now: () => polls * 5_000,
    elapsed: formatElapsed,
    log: (line) => lines.push(line),
    shouldSkip: () => (covered ? "[verify] aaaaaaaaa 已被覆盖，提前退出排队" : null),
    sleep: async () => {
      polls += 1;
      if (polls === 2) covered = true;
    },
  });
  assert.equal(release, null);
  assert.equal(polls, 2);
  assert.deepEqual(holderOf(file), { pid: 30, sha: NEXT, since: 0 }, "the running verify's lock stays untouched");
  assert.match(lines.at(-1), /提前退出排队/);
  first.release();
}));

test("an older queued verify yields to a newer descendant waiter covering its steps and exits via piggyback", () => withLock(async (file) => {
  const OLD = "1".repeat(40);
  const MID = "2".repeat(40);
  const TIP = "3".repeat(40);
  const fullSteps = ["verify", "regression", "exe", "ci"];
  const first = takeVerifyLock({ file, sha: OLD, pid: 40, isAlive: () => true, now: () => 0 });
  assert.equal(first.ok, true);
  mkdirSync(verifyWaitersDir(file), { recursive: true });
  writeFileSync(path.join(verifyWaitersDir(file), "42.json"), JSON.stringify({ pid: 42, sha: TIP, steps: fullSteps, since: 1000 }));
  let clock = 5_000;
  let polls = 0;
  let tipLock = null;
  let covered = false;
  const lines = [];
  const release = await waitForVerifyLock({
    file,
    sha: MID,
    steps: fullSteps,
    pid: 41,
    isAlive: () => true,
    now: () => clock,
    elapsed: formatElapsed,
    log: (line) => lines.push(line),
    shouldSkip: () => (covered ? "[verify] 222222222 已被 333333333 覆盖，跳过" : null),
    isDescendant: (other) => other === TIP,
    sleep: async (ms) => {
      clock += ms;
      polls += 1;
      if (polls === 1) first.release();
      if (polls === 2) tipLock = takeVerifyLock({ file, sha: TIP, pid: 42, isAlive: () => true, now: () => clock });
      if (polls === 3) {
        covered = true;
        tipLock.release();
      }
    },
  });
  assert.equal(release, null);
  assert.equal(tipLock?.ok, true, "the newer descendant claimed the lock while the older waiter yielded");
  assert.ok(lines.some((line) => /优先让它先验以便直接搭车/.test(line)));
  assert.match(lines.at(-1), /已被 333333333 覆盖/);
}));

test("a queued verify does not yield to a partial-step waiter and reclaims the lock after yieldGraceMs", () => withLock(async (file) => {
  const OLD = "1".repeat(40);
  const MID = "2".repeat(40);
  const TIP = "3".repeat(40);
  const fullSteps = ["verify", "regression", "exe", "ci"];

  const first = takeVerifyLock({ file, sha: OLD, pid: 50, isAlive: () => true, now: () => 0 });
  mkdirSync(verifyWaitersDir(file), { recursive: true });
  writeFileSync(path.join(verifyWaitersDir(file), "52.json"), JSON.stringify({ pid: 52, sha: TIP, steps: ["verify"], since: 1000 }));
  let clock = 5_000;
  let polls = 0;
  const lines = [];
  const rel1 = await waitForVerifyLock({
    file,
    sha: MID,
    steps: fullSteps,
    pid: 51,
    isAlive: () => true,
    now: () => clock,
    elapsed: formatElapsed,
    log: (line) => lines.push(line),
    isDescendant: (other) => other === TIP,
    sleep: async (ms) => {
      clock += ms;
      polls += 1;
      if (polls === 1) first.release();
    },
  });
  assert.equal(polls, 1, "does not yield to a waiter that only verifies a subset of steps");
  rel1();

  const second = takeVerifyLock({ file, sha: OLD, pid: 60, isAlive: () => true, now: () => 0 });
  writeFileSync(path.join(verifyWaitersDir(file), "62.json"), JSON.stringify({ pid: 62, sha: TIP, steps: fullSteps, since: 1000 }));
  clock = 5_000;
  polls = 0;
  const rel2 = await waitForVerifyLock({
    file,
    sha: MID,
    steps: fullSteps,
    pid: 61,
    isAlive: () => true,
    now: () => clock,
    yieldGraceMs: 10_000,
    elapsed: formatElapsed,
    log: () => {},
    isDescendant: (other) => other === TIP,
    sleep: async (ms) => {
      clock += ms;
      polls += 1;
      if (polls === 1) second.release();
    },
  });
  assert.equal(polls, 3, "yields during grace period then takes the lock if the newer waiter stalls");
  assert.equal(holderOf(file).pid, 61);
  rel2();
}));
