import assert from "node:assert/strict";
import { EventEmitter } from "node:events";
import { mkdirSync, mkdtempSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import path from "node:path";
import { PassThrough } from "node:stream";
import { after, test } from "node:test";
import { getTask, listEvents, listLeases, listRuns, openDb, upsertTask } from "../../../scripts/orchestrator/db.mjs";
import {
  acquireLease,
  heartbeatLease,
  reapStaleLeases,
  releaseLease,
  scopesConflict,
} from "../../../scripts/orchestrator/lease.mjs";
import {
  chooseModelPool,
  classifyExecution,
  parseAgyUsage,
  runHeadlessTask,
} from "../../../scripts/orchestrator/runner.mjs";
import { pickNextCandidate, runSchedulerTick, syncRepoTasks } from "../../../scripts/orchestrator/scheduler.mjs";

const scratch = mkdtempSync(path.join(tmpdir(), "fuyu-orchestrator-test-"));
after(() => rmSync(scratch, { recursive: true, force: true }));

test("concurrent lease acquisition across independent DB connections succeeds for exactly one caller", async () => {
  const dbPath = path.join(scratch, "concurrent.db");
  const db1 = openDb(dbPath);
  const db2 = openDb(dbPath);
  const db3 = openDb(dbPath);
  try {
    upsertTask(db1, { taskId: "F101", title: "Concurrent claim test", scope: ["scripts/orchestrator/"] });
    const now = 1_700_000_000_000;
    const results = await Promise.all([
      Promise.resolve().then(() => acquireLease(db1, { taskId: "F101", host: "winrel", slot: "wt-1", now })),
      Promise.resolve().then(() => acquireLease(db2, { taskId: "F101", host: "winrel", slot: "wt-2", now })),
      Promise.resolve().then(() => acquireLease(db3, { taskId: "F101", host: "mac", slot: "mac-1", now })),
    ]);
    const winners = results.filter((item) => item.ok);
    const losers = results.filter((item) => !item.ok);
    assert.equal(winners.length, 1);
    assert.equal(losers.length, 2);
    assert.equal(listLeases(db1).length, 1);
    assert.equal(getTask(db1, "F101").state, "leased");
  } finally {
    db1.close();
    db2.close();
    db3.close();
  }
});

test("scope path lock prevents overlapping directories or files while allowing disjoint scopes", () => {
  assert.ok(scopesConflict(["src/desktop/ui/features/timer/"], ["src/desktop/ui/features/timer/store.ts"]).length > 0);
  assert.equal(scopesConflict(["src/desktop/ui/features/timer/"], ["src/desktop/ui/features/todos/"]).length, 0);
  assert.ok(scopesConflict([], ["src/desktop/ui/features/timer/"], { allowEmptyOverlap: false }).length > 0);
  assert.equal(scopesConflict([], ["src/desktop/ui/features/timer/"], { allowEmptyOverlap: true }).length, 0);

  const db = openDb(":memory:");
  try {
    const now = 1_700_000_000_000;
    upsertTask(db, { taskId: "C1", title: "Timer core", scope: ["src/desktop/ui/features/timer/"] });
    upsertTask(db, { taskId: "C2", title: "Timer panel", scope: ["src/desktop/ui/features/timer/TimerPanel.tsx"] });
    upsertTask(db, { taskId: "C3", title: "Todos list", scope: ["src/desktop/ui/features/todos/"] });

    const first = acquireLease(db, { taskId: "C1", host: "winrel", slot: "wt-1", now });
    assert.equal(first.ok, true);

    const conflicting = acquireLease(db, { taskId: "C2", host: "winrel", slot: "wt-2", now });
    assert.equal(conflicting.ok, false);
    assert.equal(conflicting.reason, "scope-conflict");
    assert.equal(conflicting.conflicts[0].taskId, "C1");

    const disjoint = acquireLease(db, { taskId: "C3", host: "winrel", slot: "wt-2", now });
    assert.equal(disjoint.ok, true);
  } finally {
    db.close();
  }
});

test("expired leases are reaped, requeued with backoff, and heartbeat extends TTL", () => {
  const db = openDb(":memory:");
  try {
    const t0 = 1_700_000_000_000;
    upsertTask(db, { taskId: "D1", title: "Long running build", scope: ["scripts/perf/"] });
    const acquired = acquireLease(db, { taskId: "D1", host: "winrel", slot: "wt-1", ttlMs: 60_000, now: t0 });
    assert.equal(acquired.ok, true);

    const beat = heartbeatLease(db, acquired.lease.lease_id, { ttlMs: 60_000, now: t0 + 30_000, conversationId: "conv-1" });
    assert.equal(beat.ok, true);
    assert.equal(beat.lease.expires_at, t0 + 90_000);
    assert.equal(getTask(db, "D1").state, "running");

    assert.equal(reapStaleLeases(db, { now: t0 + 89_000, isPidAlive: () => true }).length, 0);

    const reaped = reapStaleLeases(db, { now: t0 + 91_000, isPidAlive: () => true });
    assert.equal(reaped.length, 1);
    assert.equal(reaped[0].reason, "timeout");
    assert.equal(reaped[0].nextState, "queued");
    assert.equal(listLeases(db).length, 0);

    const task = getTask(db, "D1");
    assert.equal(task.state, "queued");
    assert.equal(task.attempt_count, 1);
    assert.ok(task.cooldown_until > t0 + 91_000);
  } finally {
    db.close();
  }
});

test("dead worker PID triggers crash recovery and requeues the task for immediate re-claim", () => {
  const db = openDb(":memory:");
  try {
    const t0 = 1_700_000_000_000;
    upsertTask(db, { taskId: "D2", title: "Crash test", scope: ["scripts/gate/"] });
    const acquired = acquireLease(db, {
      taskId: "D2",
      host: "winrel",
      slot: "wt-1",
      workerPid: 999999,
      ttlMs: 600_000,
      now: t0,
    });
    assert.equal(acquired.ok, true);

    const reaped = reapStaleLeases(db, { now: t0 + 5_000, isPidAlive: () => false, crashCooldownMs: 0 });
    assert.equal(reaped.length, 1);
    assert.equal(reaped[0].reason, "crash");
    assert.equal(reaped[0].nextState, "queued");
    assert.equal(listLeases(db).length, 0);

    const reclaimed = acquireLease(db, { taskId: "D2", host: "winrel", slot: "wt-2", now: t0 + 6_000 });
    assert.equal(reclaimed.ok, true);
  } finally {
    db.close();
  }
});

test("circuit breaker trips after 3 consecutive failures while quota exhaustion does not count as failure", () => {
  const db = openDb(":memory:");
  try {
    let now = 1_700_000_000_000;
    upsertTask(db, { taskId: "E1", title: "Flaky task", scope: ["plugins/v3/official/a/"] });

    const qLease = acquireLease(db, { taskId: "E1", host: "winrel", slot: "wt-1", now });
    assert.equal(qLease.ok, true);
    const qRes = releaseLease(db, qLease.lease.lease_id, {
      outcome: "quota_exhausted",
      error: "429 limit",
      cooldownUntil: now + 1000,
      now,
    });
    assert.equal(qRes.state, "queued");
    assert.equal(qRes.attemptCount, 0);

    now += 2000;
    for (let attempt = 1; attempt <= 3; attempt++) {
      const lease = acquireLease(db, { taskId: "E1", host: "winrel", slot: "wt-1", now });
      assert.equal(lease.ok, true, `attempt ${attempt}`);
      const released = releaseLease(db, lease.lease.lease_id, {
        outcome: "failed",
        error: `failure-${attempt}`,
        now,
        backoffMs: [1000, 1000, 1000],
      });
      if (attempt < 3) {
        assert.equal(released.state, "queued");
        assert.equal(released.attemptCount, attempt);
        now += 2000;
      } else {
        assert.equal(released.state, "blocked");
        assert.equal(released.tripped, true);
      }
    }

    const blockedAttempt = acquireLease(db, { taskId: "E1", host: "winrel", slot: "wt-1", now: now + 100_000 });
    assert.equal(blockedAttempt.ok, false);
    assert.equal(blockedAttempt.reason, "state:blocked");
    assert.ok(listEvents(db, { kind: "circuit_breaker_tripped" }).length === 1);
  } finally {
    db.close();
  }
});

test("agy usage parser and pool selector switch pools below 20% and pause when both pools are low", () => {
  const sample = JSON.stringify({
    status: "SUCCESS",
    command: {
      name: "usage",
      data: {
        groups: [
          {
            name: "Gemini Models",
            buckets: [
              { id: "gemini-weekly", window: "weekly", remaining_fraction: 0.12, reset_time: "2026-12-13T03:00:00Z" },
              { id: "gemini-5h", window: "5h", remaining_fraction: 0.85, reset_time: "2026-12-07T18:00:00Z" },
            ],
          },
          {
            name: "Claude and GPT models",
            buckets: [
              { id: "3p-weekly", window: "weekly", remaining_fraction: 0.45, reset_time: "2026-12-10T11:00:00Z" },
            ],
          },
        ],
      },
    },
  });
  const parsed = { ok: true, ...parseAgyUsage(sample) };
  const switched = chooseModelPool(parsed, { minFraction: 0.2, preferred: "gemini" });
  assert.equal(switched.allowed, true);
  assert.equal(switched.pool, "3p");
  assert.equal(switched.switched, true);

  const lowBoth = {
    ok: true,
    pools: {
      gemini: { minFraction: 0.1, resetAt: 1000 },
      "3p": { minFraction: 0.15, resetAt: 2000 },
    },
  };
  const paused = chooseModelPool(lowBoth, { minFraction: 0.2 });
  assert.equal(paused.allowed, false);
  assert.equal(paused.reason, "quota_exhausted");
  assert.equal(paused.resetAt, 1000);
});

test("runHeadlessTask streams heartbeats, enforces silence timeout, classifies errors, and skips spawn in dryRun", async () => {
  let spawned = false;
  const dry = await runHeadlessTask({
    task: { task_id: "F9" },
    prompt: "hello",
    workdir: scratch,
    dryRun: true,
    spawnFn: () => {
      spawned = true;
      throw new Error("should not spawn");
    },
  });
  assert.equal(dry.outcome, "dry_run");
  assert.equal(spawned, false);

  const beats = [];
  const fakeSpawn = () => {
    const child = new EventEmitter();
    child.pid = 4321;
    child.stdout = new PassThrough();
    child.stderr = new PassThrough();
    setTimeout(() => {
      child.stdout.write(`${JSON.stringify({ type: "step_update", conversation_id: "c-9", tool_name: "read_file" })}\n`);
      child.stdout.write(`${JSON.stringify({ type: "result", status: "SUCCESS", usage: { total_tokens: 120 } })}\n`);
      child.stdout.end();
      child.emit("close", 0);
    }, 10);
    return child;
  };
  const okRun = await runHeadlessTask({
    task: { task_id: "F9" },
    prompt: "work",
    workdir: scratch,
    dryRun: false,
    onHeartbeat: (info) => beats.push(info),
    spawnFn: fakeSpawn,
  });
  assert.equal(okRun.outcome, "done");
  assert.equal(okRun.conversationId, "c-9");
  assert.equal(beats.length, 2);

  let killedPid = null;
  let activeChild = null;
  const hangingSpawn = () => {
    const child = new EventEmitter();
    child.pid = 7777;
    child.stdout = new PassThrough();
    child.stderr = new PassThrough();
    activeChild = child;
    return child;
  };
  const timedOut = await runHeadlessTask({
    task: { task_id: "F10" },
    prompt: "hang",
    workdir: scratch,
    dryRun: false,
    silenceTimeoutMs: 60,
    spawnFn: hangingSpawn,
    killFn: (pid) => {
      killedPid = pid;
      activeChild.emit("close", 1);
      return true;
    },
  });
  assert.equal(killedPid, 7777);
  assert.equal(timedOut.outcome, "timeout");
  assert.equal(timedOut.reason, "silence-timeout");
});

test("classifyExecution distinguishes waiting permission, 429 quota, timeout, and crash", () => {
  assert.equal(classifyExecution({ exitCode: 1, resultEvent: { status: "WAITING" } }).outcome, "permission_denied");
  assert.equal(classifyExecution({ exitCode: 1, stderr: "HTTP 429 rate limit" }).outcome, "quota_exhausted");
  assert.equal(classifyExecution({ exitCode: 1, silenceTimedOut: true }).outcome, "timeout");
  assert.equal(classifyExecution({ exitCode: null, stderr: "" }).outcome, "crash");
});

test("scheduler syncs docs/tasks, filters blocked/user/mac/real-device tasks, and executes dry-run ticks safely", async () => {
  const repo = path.join(scratch, "fake-repo");
  mkdirSync(path.join(repo, "docs", "tasks", "C"), { recursive: true });
  mkdirSync(path.join(repo, "docs", "tasks", "G"), { recursive: true });
  mkdirSync(path.join(repo, "docs", "tasks", "0-archive", "C"), { recursive: true });
  writeFileSync(
    path.join(repo, "docs", "tasks", "README.md"),
    "# 任务\n\n## 分组\n\n| 分组 | 名称 | 放什么 |\n|---|---|---|\n| C | 新功能 | 新功能 |\n| G | macOS | Mac |\n",
  );
  writeFileSync(
    path.join(repo, "docs", "tasks", "C", "C10.md"),
    "---\nid: C10\ntitle: 修复计时器边界\nstatus: 待做\nscope: src/desktop/ui/features/timer/\n---\n",
  );
  writeFileSync(
    path.join(repo, "docs", "tasks", "C", "C11.md"),
    "---\nid: C11\ntitle: 计时器样式微调\nstatus: 待做\nscope: src/desktop/ui/features/timer/Timer.css\n---\n",
  );
  writeFileSync(
    path.join(repo, "docs", "tasks", "C", "C12.md"),
    "---\nid: C12\ntitle: 待办导出\nstatus: 待做\nscope: src/desktop/ui/features/todos/\n---\n",
  );
  writeFileSync(
    path.join(repo, "docs", "tasks", "C", "C13.md"),
    "---\nid: C13\ntitle: 依赖未完任务\nstatus: 待做\ndepends: C10\nscope: src/desktop/ui/features/ask/\n---\n",
  );
  writeFileSync(
    path.join(repo, "docs", "tasks", "C", "C14.md"),
    "---\nid: C14\ntitle: 真机实测某功能\nstatus: 待做\n---\n",
  );
  writeFileSync(
    path.join(repo, "docs", "tasks", "G", "G5.md"),
    "---\nid: G5\ntitle: Mac 刘海适配\nstatus: 待做\n---\n",
  );

  const db = openDb(":memory:");
  try {
    const syncRes = syncRepoTasks(db, repo);
    assert.equal(syncRes.synced, 6);

    const tick = await runSchedulerTick(db, {
      root: repo,
      host: "winrel",
      slots: ["wt-1", "wt-2"],
      allowedPlatforms: ["any", "win"],
      allowRealDevice: false,
      dryRun: true,
      readUsageFn: () => ({ ok: true, pools: { gemini: { minFraction: 0.7 }, "3p": { minFraction: 0.5 } } }),
    });

    assert.deepEqual(
      tick.dispatched.map((item) => item.taskId),
      ["C10", "C12"],
    );
    assert.ok(tick.skipped.some((item) => item.taskId === "C11" && item.reason.startsWith("scope-conflict:C10")));
    assert.equal(listLeases(db).length, 0);
    assert.equal(listRuns(db).length, 2);

    const nextPick = pickNextCandidate(db, { allowedPlatforms: ["any", "win"], allowRealDevice: false });
    assert.equal(nextPick.candidate.task_id, "C10");
  } finally {
    db.close();
  }
});
