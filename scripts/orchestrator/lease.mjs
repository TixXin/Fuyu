import { randomUUID } from "node:crypto";
import { scopeOverlap } from "../tasks/taskFile.mjs";
import { getLease, getTask, listLeases, recordEvent, withImmediateTx } from "./db.mjs";

export const DEFAULT_LEASE_TTL_MS = 15 * 60 * 1000;
export const MAX_FAILURES = 3;
export const BACKOFF_MS = Object.freeze([2 * 60_000, 10 * 60_000, 30 * 60_000]);

export const HOT_FILES = Object.freeze([
  "package.json",
  "docs/architecture/contracts.md",
  "docs/architecture/contracts/",
  "docs/architecture/platforms.md",
  "src/desktop/tauri/Cargo.toml",
  "src/fuyu/Cargo.toml",
  "src/fuyu/app/Cargo.toml",
  "src/desktop/tauri/src/lib.rs",
  "src/desktop/tauri/crates/fuyu-kernel/Cargo.toml",
  "src/desktop/tauri/crates/fuyu-kernel/src/lib.rs",
  "src/desktop/ui/windows/settings/searchIndex.json",
]);

export function normalizeScope(entries) {
  const list = Array.isArray(entries) ? entries : [];
  const seen = new Set();
  const normalized = [];
  for (const raw of list) {
    const cleaned = String(raw ?? "")
      .trim()
      .replaceAll("\\", "/")
      .replace(/^\.\//, "");
    if (!cleaned || seen.has(cleaned)) continue;
    seen.add(cleaned);
    normalized.push(cleaned);
  }
  return normalized;
}

export function scopesConflict(scopeA, scopeB, { allowEmptyOverlap = false } = {}) {
  const a = normalizeScope(scopeA);
  const b = normalizeScope(scopeB);
  if (a.length === 0 || b.length === 0) {
    return allowEmptyOverlap ? [] : ["<unscoped>"];
  }
  return scopeOverlap(a, b);
}

export function findScopeConflicts(candidateScope, activeLeases, { allowEmptyOverlap = false } = {}) {
  const conflicts = [];
  for (const lease of activeLeases) {
    const overlap = scopesConflict(candidateScope, lease.scope, { allowEmptyOverlap });
    if (overlap.length > 0) {
      conflicts.push({
        taskId: lease.task_id,
        leaseId: lease.lease_id,
        host: lease.host,
        slot: lease.slot,
        overlap,
      });
    }
  }
  return conflicts;
}

export function defaultIsPidAlive(pid) {
  if (!Number.isInteger(pid) || pid <= 0) return false;
  try {
    process.kill(pid, 0);
    return true;
  } catch (error) {
    return error?.code === "EPERM";
  }
}

export function acquireLease(
  db,
  {
    taskId,
    host,
    slot,
    workerPid = null,
    scope = null,
    ttlMs = DEFAULT_LEASE_TTL_MS,
    now = Date.now(),
    maxFailures = MAX_FAILURES,
    allowEmptyOverlap = false,
  },
) {
  return withImmediateTx(db, () => {
    const task = getTask(db, taskId);
    if (!task) return { ok: false, reason: "not-found" };
    if (task.state !== "queued") return { ok: false, reason: `state:${task.state}` };
    if (task.attempt_count >= maxFailures) return { ok: false, reason: "circuit-open" };
    if (task.cooldown_until > now) {
      return { ok: false, reason: "cooldown", cooldownUntil: task.cooldown_until };
    }

    const active = listLeases(db);
    if (active.some((item) => item.task_id === taskId)) {
      return { ok: false, reason: "already-leased" };
    }
    if (active.some((item) => item.host === host && item.slot === slot)) {
      return { ok: false, reason: "slot-busy" };
    }

    const effectiveScope = normalizeScope(scope ?? task.scope);
    const conflicts = findScopeConflicts(effectiveScope, active, { allowEmptyOverlap });
    if (conflicts.length > 0) {
      return { ok: false, reason: "scope-conflict", conflicts };
    }

    const leaseId = randomUUID();
    const expiresAt = now + ttlMs;
    db.prepare(`
      INSERT INTO leases (
        lease_id, task_id, host, slot, worker_pid, conversation_id,
        acquired_at, heartbeat_at, expires_at, scope_json
      ) VALUES (?, ?, ?, ?, ?, NULL, ?, ?, ?, ?)
    `).run(leaseId, taskId, host, slot, workerPid, now, now, expiresAt, JSON.stringify(effectiveScope));

    db.prepare("UPDATE tasks SET state = 'leased', updated_at = ? WHERE task_id = ?").run(now, taskId);
    recordEvent(db, {
      kind: "lease_acquired",
      taskId,
      leaseId,
      payload: { host, slot, workerPid, scope: effectiveScope, expiresAt },
      at: now,
    });
    return { ok: true, lease: getLease(db, leaseId) };
  });
}

export function heartbeatLease(
  db,
  leaseId,
  { ttlMs = DEFAULT_LEASE_TTL_MS, workerPid = undefined, conversationId = undefined, now = Date.now() } = {},
) {
  return withImmediateTx(db, () => {
    const lease = getLease(db, leaseId);
    if (!lease) return { ok: false, reason: "not-found" };
    const nextPid = workerPid !== undefined ? workerPid : lease.worker_pid;
    const nextConv = conversationId !== undefined ? conversationId : lease.conversation_id;
    const expiresAt = now + ttlMs;
    db.prepare(
      "UPDATE leases SET heartbeat_at = ?, expires_at = ?, worker_pid = ?, conversation_id = ? WHERE lease_id = ?",
    ).run(now, expiresAt, nextPid, nextConv, leaseId);
    db.prepare("UPDATE tasks SET state = 'running', updated_at = ? WHERE task_id = ?").run(now, lease.task_id);
    return { ok: true, lease: getLease(db, leaseId) };
  });
}

export function releaseLease(
  db,
  leaseId,
  {
    outcome,
    error = null,
    cooldownUntil = null,
    now = Date.now(),
    maxFailures = MAX_FAILURES,
    backoffMs = BACKOFF_MS,
  },
) {
  return withImmediateTx(db, () => {
    const lease = getLease(db, leaseId);
    if (!lease) return { ok: false, reason: "not-found" };
    const task = getTask(db, lease.task_id);
    db.prepare("DELETE FROM leases WHERE lease_id = ?").run(leaseId);
    if (!task) return { ok: true, state: "deleted" };

    if (outcome === "done") {
      db.prepare(
        "UPDATE tasks SET state = 'done', last_error = NULL, cooldown_until = 0, updated_at = ? WHERE task_id = ?",
      ).run(now, task.task_id);
      recordEvent(db, { kind: "lease_completed", taskId: task.task_id, leaseId, at: now });
      return { ok: true, state: "done", attemptCount: task.attempt_count };
    }

    if (outcome === "dry_run") {
      db.prepare("UPDATE tasks SET state = 'queued', updated_at = ? WHERE task_id = ?").run(now, task.task_id);
      return { ok: true, state: "queued", attemptCount: task.attempt_count };
    }

    if (outcome === "quota_exhausted") {
      const nextCooldown = cooldownUntil ?? now + 15 * 60_000;
      db.prepare(
        "UPDATE tasks SET state = 'queued', cooldown_until = ?, last_error = ?, updated_at = ? WHERE task_id = ?",
      ).run(nextCooldown, error ?? "quota_exhausted", now, task.task_id);
      recordEvent(db, {
        kind: "quota_cooldown",
        taskId: task.task_id,
        leaseId,
        payload: { cooldownUntil: nextCooldown, error },
        at: now,
      });
      return { ok: true, state: "queued", attemptCount: task.attempt_count, cooldownUntil: nextCooldown };
    }

    if (outcome === "permission_denied") {
      db.prepare(
        "UPDATE tasks SET state = 'needs_human', last_error = ?, updated_at = ? WHERE task_id = ?",
      ).run(error ?? "permission_denied", now, task.task_id);
      recordEvent(db, {
        kind: "permission_denied",
        taskId: task.task_id,
        leaseId,
        payload: { error },
        at: now,
      });
      return { ok: true, state: "needs_human", attemptCount: task.attempt_count };
    }

    const attempts = task.attempt_count + 1;
    if (attempts >= maxFailures) {
      db.prepare(
        "UPDATE tasks SET state = 'blocked', attempt_count = ?, last_error = ?, updated_at = ? WHERE task_id = ?",
      ).run(attempts, error ?? outcome, now, task.task_id);
      recordEvent(db, {
        kind: "circuit_breaker_tripped",
        taskId: task.task_id,
        leaseId,
        payload: { attempts, outcome, error },
        at: now,
      });
      return { ok: true, state: "blocked", attemptCount: attempts, tripped: true };
    }

    const delay = backoffMs[Math.min(attempts - 1, backoffMs.length - 1)] ?? 2 * 60_000;
    const nextCooldown = cooldownUntil ?? now + delay;
    db.prepare(
      "UPDATE tasks SET state = 'queued', attempt_count = ?, cooldown_until = ?, last_error = ?, updated_at = ? WHERE task_id = ?",
    ).run(attempts, nextCooldown, error ?? outcome, now, task.task_id);
    recordEvent(db, {
      kind: "lease_requeued",
      taskId: task.task_id,
      leaseId,
      payload: { attempts, outcome, error, cooldownUntil: nextCooldown },
      at: now,
    });
    return { ok: true, state: "queued", attemptCount: attempts, cooldownUntil: nextCooldown };
  });
}

export function reapStaleLeases(
  db,
  {
    now = Date.now(),
    isPidAlive = defaultIsPidAlive,
    maxFailures = MAX_FAILURES,
    backoffMs = BACKOFF_MS,
    crashCooldownMs = 0,
  } = {},
) {
  const reaped = [];
  for (const lease of listLeases(db)) {
    const expired = lease.expires_at <= now;
    const crashed = !expired && lease.worker_pid !== null && !isPidAlive(lease.worker_pid);
    if (!expired && !crashed) continue;
    const outcome = expired ? "timeout" : "crash";
    const error = expired
      ? `lease expired at ${new Date(lease.expires_at).toISOString()}`
      : `worker pid ${lease.worker_pid} exited unexpectedly`;
    const result = releaseLease(db, lease.lease_id, {
      outcome,
      error,
      cooldownUntil: crashed ? now + crashCooldownMs : null,
      now,
      maxFailures,
      backoffMs,
    });
    reaped.push({
      leaseId: lease.lease_id,
      taskId: lease.task_id,
      reason: outcome,
      nextState: result.state,
      attemptCount: result.attemptCount,
      tripped: Boolean(result.tripped),
    });
  }
  return reaped;
}
