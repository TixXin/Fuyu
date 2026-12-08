import { randomUUID } from "node:crypto";
import { blockers, forUser, index, progress } from "../tasks/taskBoard.mjs";
import { CLOSED_STATUSES, compareIds, groupOf } from "../tasks/taskFile.mjs";
import { readAll, readGroups } from "../tasks/taskRepo.mjs";
import { readRemoteClaims } from "./claims.mjs";
import {
  getTask,
  listLeases,
  listTasks,
  recordEvent,
  recordRunFinish,
  recordRunStart,
  upsertTask,
} from "./db.mjs";
import {
  MAX_FAILURES,
  acquireLease,
  findScopeConflicts,
  heartbeatLease,
  normalizeScope,
  reapStaleLeases,
  releaseLease,
} from "./lease.mjs";
import { chooseModelPool, readAgyUsage, runHeadlessTask } from "./runner.mjs";

const MAC_ONLY_RE = /\bmac(?:os)?\b|刘海|触控板|钥匙串|公证|WKWebView/i;
const WIN_ONLY_RE = /\bwin(?:dows|32|rel)?\b|任务栏|托盘|GDI|WebView2|MSIX|PowerShell/i;
const REAL_DEVICE_RE = /真机|真岛|实测|验收/;
const NEEDS_USER_BODY_RE = /\bM365\b|Microsoft\s*365|Microsoft\s*账号|Microsoft\s*账户|安装\s*OBS|装\s*OBS|真实\s*API\s*Key|真实账号|真实账户|真实邮箱/i;

export function inferPlatform(task) {
  const id = task.fields.id;
  if (groupOf(id) === "G") return "mac";
  const text = `${task.fields.title ?? ""}\n${task.body ?? ""}`;
  const hasMac = MAC_ONLY_RE.test(text);
  const hasWin = WIN_ONLY_RE.test(text);
  if (hasMac && !hasWin) return "mac";
  if (hasWin && !hasMac) return "win";
  return "any";
}

export function inferKind(task) {
  const scope = normalizeScope(task.fields.scope);
  const fullText = `${task.fields.title ?? ""}\n${task.body ?? ""}`;
  if (NEEDS_USER_BODY_RE.test(fullText)) return "needs_user";
  if (REAL_DEVICE_RE.test(task.fields.title ?? "")) return "real_device";
  if (scope.length > 0 && scope.every((entry) => entry.startsWith("docs/"))) return "docs";
  return "code";
}

export function syncRepoTasks(db, root, { now = Date.now(), remoteClaims = null } = {}) {
  const all = readAll(root);
  const groups = readGroups(root);
  const externalClaims = remoteClaims ?? readRemoteClaims(root);
  const { byId, children } = index(all);
  const rankOf = (id) => {
    const idx = groups.findIndex((group) => group.code === groupOf(id));
    return idx === -1 ? groups.length : idx;
  };
  const sorted = [...all].sort(
    (a, b) => rankOf(a.fields.id) - rankOf(b.fields.id) || compareIds(a.fields.id, b.fields.id),
  );

  let synced = 0;
  for (let i = 0; i < sorted.length; i++) {
    const task = sorted[i];
    const id = task.fields.id;
    const closed = CLOSED_STATUSES.includes(task.fields.status);
    const parentCounts = progress(task, children);
    const hasOpenChildren = Boolean(parentCounts && parentCounts.done < parentCounts.total);
    const waiting = blockers(task, byId);
    const activeLease = listLeases(db).find((lease) => lease.task_id === id);
    const kind = inferKind(task);
    const claimedRemotely = externalClaims instanceof Map ? externalClaims.has(id) : Boolean(externalClaims?.has?.(id));

    let state = "queued";
    let forceState = null;
    if (closed) {
      state = "done";
      forceState = "done";
    } else if (forUser(task) || kind === "needs_user") {
      state = "needs_human";
      forceState = "needs_human";
    } else if (hasOpenChildren) {
      state = "parent";
      forceState = "parent";
    } else if ((task.fields.status === "进行中" || claimedRemotely) && !activeLease) {
      state = "claimed_externally";
      forceState = "claimed_externally";
    } else if (activeLease) {
      state = "leased";
    } else {
      const existing = getTask(db, id);
      if (existing && (existing.state === "claimed_externally" || existing.state === "needs_human" || existing.state === "parent")) {
        forceState = "queued";
      }
    }

    upsertTask(
      db,
      {
        taskId: id,
        title: task.fields.title,
        issueNumber: task.fields.issue ? Number(task.fields.issue) : null,
        platform: inferPlatform(task),
        kind,
        priority: rankOf(id) * 1000 + i,
        depends: waiting,
        scope: normalizeScope(task.fields.scope),
        state,
        forceState,
        sourceStatus: task.fields.status,
      },
      now,
    );
    synced += 1;
  }
  return { synced, total: sorted.length, remoteClaimCount: externalClaims?.size ?? 0 };
}

export function pickNextCandidate(
  db,
  {
    allowedPlatforms = ["any", "win"],
    allowRealDevice = false,
    now = Date.now(),
    maxFailures = MAX_FAILURES,
    allowEmptyOverlap = false,
  } = {},
) {
  const all = listTasks(db);
  const stateById = new Map(all.map((task) => [task.task_id, task.state]));
  const activeLeases = listLeases(db);
  const skipped = [];

  for (const task of all) {
    if (task.state !== "queued") continue;
    if (task.attempt_count >= maxFailures) {
      skipped.push({ taskId: task.task_id, reason: "circuit-open" });
      continue;
    }
    if (task.cooldown_until > now) {
      skipped.push({ taskId: task.task_id, reason: "cooldown", cooldownUntil: task.cooldown_until });
      continue;
    }
    if (!allowedPlatforms.includes(task.platform)) {
      skipped.push({ taskId: task.task_id, reason: `platform:${task.platform}` });
      continue;
    }
    if (task.kind === "real_device" && !allowRealDevice) {
      skipped.push({ taskId: task.task_id, reason: "real-device-disabled" });
      continue;
    }
    const openDeps = task.depends.filter((dep) => stateById.has(dep) && stateById.get(dep) !== "done");
    if (openDeps.length > 0) {
      skipped.push({ taskId: task.task_id, reason: `depends:${openDeps.join(",")}` });
      continue;
    }
    const conflicts = findScopeConflicts(task.scope, activeLeases, { allowEmptyOverlap });
    if (conflicts.length > 0) {
      skipped.push({
        taskId: task.task_id,
        reason: `scope-conflict:${conflicts.map((item) => item.taskId).join(",")}`,
      });
      continue;
    }
    return { candidate: task, skipped };
  }
  return { candidate: null, skipped };
}

export async function runSchedulerTick(
  db,
  {
    root = null,
    host = "winrel",
    slots = ["wt-1", "wt-2"],
    allowedPlatforms = ["any", "win"],
    allowRealDevice = false,
    dryRun = true,
    now = Date.now(),
    minQuota = 0.2,
    preferredPool = "gemini",
    allowEmptyOverlap = false,
    readUsageFn = readAgyUsage,
    runTaskFn = runHeadlessTask,
    isPidAlive = undefined,
    buildPrompt = (task) => `Work on task ${task.task_id}: ${task.title}`,
    workdirForSlot = () => root ?? process.cwd(),
  } = {},
) {
  const reaped = reapStaleLeases(db, { now, ...(isPidAlive ? { isPidAlive } : {}) });
  const synced = root ? syncRepoTasks(db, root, { now }) : null;
  const usage = readUsageFn();
  const poolChoice = chooseModelPool(usage, { minFraction: minQuota, preferred: preferredPool });

  if (!poolChoice.allowed) {
    recordEvent(db, {
      kind: "dispatch_paused_quota",
      payload: { reason: poolChoice.reason, resetAt: poolChoice.resetAt, pools: usage.pools },
      at: now,
    });
    return { now, reaped, synced, usage, poolChoice, dispatched: [], skipped: [] };
  }

  const busySlots = new Set(listLeases(db).filter((lease) => lease.host === host).map((lease) => lease.slot));
  const freeSlots = slots.filter((slot) => !busySlots.has(slot));
  const dispatched = [];
  const dryRunLeases = [];
  let lastSkipped = [];

  for (const slot of freeSlots) {
    const picked = pickNextCandidate(db, {
      allowedPlatforms,
      allowRealDevice,
      now,
      allowEmptyOverlap,
    });
    lastSkipped = picked.skipped;
    if (!picked.candidate) break;

    const acquired = acquireLease(db, {
      taskId: picked.candidate.task_id,
      host,
      slot,
      now,
      allowEmptyOverlap,
    });
    if (!acquired.ok) {
      lastSkipped.push({ taskId: picked.candidate.task_id, reason: acquired.reason });
      continue;
    }

    const lease = acquired.lease;
    const runId = randomUUID();
    recordRunStart(db, {
      runId,
      taskId: picked.candidate.task_id,
      host,
      slot,
      model: poolChoice.pool,
      startedAt: now,
      status: dryRun ? "dry_run" : "running",
      dryRun,
    });

    if (dryRun) {
      dryRunLeases.push(lease.lease_id);
      recordRunFinish(db, runId, {
        endedAt: now,
        exitCode: 0,
        status: "dry_run",
        failureReason: null,
      });
      recordEvent(db, {
        kind: "dry_run_plan",
        taskId: picked.candidate.task_id,
        leaseId: lease.lease_id,
        runId,
        payload: {
          title: picked.candidate.title,
          slot,
          pool: poolChoice.pool,
          platform: picked.candidate.platform,
          kind: picked.candidate.kind,
          scope: picked.candidate.scope,
        },
        at: now,
      });
      dispatched.push({
        taskId: picked.candidate.task_id,
        title: picked.candidate.title,
        slot,
        pool: poolChoice.pool,
        runId,
        dryRun: true,
      });
      continue;
    }

    const result = await runTaskFn({
      task: picked.candidate,
      lease,
      prompt: buildPrompt(picked.candidate),
      workdir: workdirForSlot(slot),
      model: poolChoice.pool,
      dryRun: false,
      onStart: ({ pid }) => heartbeatLease(db, lease.lease_id, { workerPid: pid }),
      onHeartbeat: ({ conversationId, pid }) => heartbeatLease(db, lease.lease_id, { conversationId, workerPid: pid }),
    });
    recordRunFinish(db, runId, {
      endedAt: Date.now(),
      exitCode: result.exitCode,
      status: result.outcome,
      failureReason: result.reason,
      tokenUsage: result.usage,
    });
    releaseLease(db, lease.lease_id, {
      outcome: result.outcome,
      error: result.reason,
      cooldownUntil: result.outcome === "quota_exhausted" ? poolChoice.resetAt : null,
    });
    dispatched.push({
      taskId: picked.candidate.task_id,
      title: picked.candidate.title,
      slot,
      pool: poolChoice.pool,
      runId,
      outcome: result.outcome,
      dryRun: false,
    });
  }

  for (const leaseId of dryRunLeases) {
    releaseLease(db, leaseId, { outcome: "dry_run", now });
  }

  return { now, reaped, synced, usage, poolChoice, dispatched, skipped: lastSkipped };
}
