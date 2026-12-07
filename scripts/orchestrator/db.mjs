import { mkdirSync } from "node:fs";
import path from "node:path";
import { DatabaseSync } from "node:sqlite";

const SCHEMA_SQL = `
CREATE TABLE IF NOT EXISTS tasks (
  task_id TEXT PRIMARY KEY,
  title TEXT NOT NULL,
  issue_number INTEGER,
  platform TEXT NOT NULL DEFAULT 'any',
  kind TEXT NOT NULL DEFAULT 'code',
  priority INTEGER NOT NULL DEFAULT 50,
  depends_json TEXT NOT NULL DEFAULT '[]',
  scope_json TEXT NOT NULL DEFAULT '[]',
  state TEXT NOT NULL DEFAULT 'queued',
  attempt_count INTEGER NOT NULL DEFAULT 0,
  cooldown_until INTEGER NOT NULL DEFAULT 0,
  last_error TEXT,
  source_status TEXT NOT NULL DEFAULT '待做',
  updated_at INTEGER NOT NULL
);

CREATE TABLE IF NOT EXISTS leases (
  lease_id TEXT PRIMARY KEY,
  task_id TEXT NOT NULL UNIQUE,
  host TEXT NOT NULL,
  slot TEXT NOT NULL,
  worker_pid INTEGER,
  conversation_id TEXT,
  acquired_at INTEGER NOT NULL,
  heartbeat_at INTEGER NOT NULL,
  expires_at INTEGER NOT NULL,
  scope_json TEXT NOT NULL DEFAULT '[]',
  FOREIGN KEY (task_id) REFERENCES tasks(task_id) ON DELETE CASCADE
);

CREATE TABLE IF NOT EXISTS runs (
  run_id TEXT PRIMARY KEY,
  task_id TEXT NOT NULL,
  host TEXT NOT NULL,
  slot TEXT NOT NULL,
  model TEXT,
  started_at INTEGER NOT NULL,
  ended_at INTEGER,
  exit_code INTEGER,
  status TEXT NOT NULL,
  failure_reason TEXT,
  commit_sha TEXT,
  pr_number INTEGER,
  token_usage_json TEXT,
  log_path TEXT,
  dry_run INTEGER NOT NULL DEFAULT 0
);

CREATE TABLE IF NOT EXISTS telemetry_events (
  id INTEGER PRIMARY KEY AUTOINCREMENT,
  at INTEGER NOT NULL,
  kind TEXT NOT NULL,
  task_id TEXT,
  lease_id TEXT,
  run_id TEXT,
  payload_json TEXT NOT NULL DEFAULT '{}'
);

CREATE INDEX IF NOT EXISTS idx_tasks_state_priority ON tasks(state, priority);
CREATE INDEX IF NOT EXISTS idx_leases_expires ON leases(expires_at);
CREATE INDEX IF NOT EXISTS idx_runs_task ON runs(task_id, started_at);
CREATE INDEX IF NOT EXISTS idx_events_at ON telemetry_events(at);
`;

export function openDb(dbPath) {
  if (dbPath !== ":memory:") {
    mkdirSync(path.dirname(dbPath), { recursive: true });
  }
  const db = new DatabaseSync(dbPath);
  db.exec("PRAGMA journal_mode = WAL;");
  db.exec("PRAGMA busy_timeout = 5000;");
  db.exec("PRAGMA foreign_keys = ON;");
  db.exec(SCHEMA_SQL);
  return db;
}

export function withImmediateTx(db, fn) {
  db.exec("BEGIN IMMEDIATE;");
  try {
    const result = fn();
    db.exec("COMMIT;");
    return result;
  } catch (error) {
    try {
      db.exec("ROLLBACK;");
    } catch {
      return Promise.reject(error);
    }
    throw error;
  }
}

export function parseJson(text, fallback) {
  try {
    return text ? JSON.parse(text) : fallback;
  } catch {
    return fallback;
  }
}

function hydrateTask(row) {
  if (!row) return null;
  return {
    ...row,
    depends: parseJson(row.depends_json, []),
    scope: parseJson(row.scope_json, []),
  };
}

function hydrateLease(row) {
  if (!row) return null;
  return {
    ...row,
    scope: parseJson(row.scope_json, []),
  };
}

export function upsertTask(db, task, now = Date.now()) {
  const existing = getTask(db, task.taskId);
  const nextState = existing
    ? task.forceState ?? (existing.state === "done" && task.state !== "done" ? task.state : existing.state)
    : task.state ?? "queued";
  const stmt = db.prepare(`
    INSERT INTO tasks (
      task_id, title, issue_number, platform, kind, priority,
      depends_json, scope_json, state, attempt_count, cooldown_until,
      last_error, source_status, updated_at
    ) VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)
    ON CONFLICT(task_id) DO UPDATE SET
      title = excluded.title,
      issue_number = excluded.issue_number,
      platform = excluded.platform,
      kind = excluded.kind,
      priority = excluded.priority,
      depends_json = excluded.depends_json,
      scope_json = excluded.scope_json,
      state = excluded.state,
      source_status = excluded.source_status,
      updated_at = excluded.updated_at
  `);
  stmt.run(
    task.taskId,
    task.title,
    task.issueNumber ?? null,
    task.platform ?? "any",
    task.kind ?? "code",
    task.priority ?? 50,
    JSON.stringify(task.depends ?? []),
    JSON.stringify(task.scope ?? []),
    nextState,
    existing ? existing.attempt_count : task.attemptCount ?? 0,
    existing ? existing.cooldown_until : task.cooldownUntil ?? 0,
    existing ? existing.last_error : task.lastError ?? null,
    task.sourceStatus ?? "待做",
    now,
  );
  return getTask(db, task.taskId);
}

export function getTask(db, taskId) {
  const row = db.prepare("SELECT * FROM tasks WHERE task_id = ?").get(taskId);
  return hydrateTask(row);
}

export function listTasks(db, { state = null } = {}) {
  const rows = state
    ? db.prepare("SELECT * FROM tasks WHERE state = ? ORDER BY priority ASC, task_id ASC").all(state)
    : db.prepare("SELECT * FROM tasks ORDER BY priority ASC, task_id ASC").all();
  return rows.map(hydrateTask);
}

export function listLeases(db) {
  return db.prepare("SELECT * FROM leases ORDER BY acquired_at ASC").all().map(hydrateLease);
}

export function getLease(db, leaseId) {
  return hydrateLease(db.prepare("SELECT * FROM leases WHERE lease_id = ?").get(leaseId));
}

export function recordEvent(db, { kind, taskId = null, leaseId = null, runId = null, payload = {}, at = Date.now() }) {
  db.prepare(
    "INSERT INTO telemetry_events (at, kind, task_id, lease_id, run_id, payload_json) VALUES (?, ?, ?, ?, ?, ?)",
  ).run(at, kind, taskId, leaseId, runId, JSON.stringify(payload));
}

export function listEvents(db, { limit = 100, kind = null } = {}) {
  const rows = kind
    ? db.prepare("SELECT * FROM telemetry_events WHERE kind = ? ORDER BY id DESC LIMIT ?").all(kind, limit)
    : db.prepare("SELECT * FROM telemetry_events ORDER BY id DESC LIMIT ?").all(limit);
  return rows.map((row) => ({ ...row, payload: parseJson(row.payload_json, {}) }));
}

export function recordRunStart(db, run) {
  db.prepare(`
    INSERT INTO runs (
      run_id, task_id, host, slot, model, started_at, status, log_path, dry_run
    ) VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?)
  `).run(
    run.runId,
    run.taskId,
    run.host,
    run.slot,
    run.model ?? null,
    run.startedAt ?? Date.now(),
    run.status ?? "running",
    run.logPath ?? null,
    run.dryRun ? 1 : 0,
  );
}

export function recordRunFinish(db, runId, result) {
  db.prepare(`
    UPDATE runs
    SET ended_at = ?, exit_code = ?, status = ?, failure_reason = ?,
        commit_sha = ?, pr_number = ?, token_usage_json = ?
    WHERE run_id = ?
  `).run(
    result.endedAt ?? Date.now(),
    result.exitCode ?? null,
    result.status,
    result.failureReason ?? null,
    result.commitSha ?? null,
    result.prNumber ?? null,
    result.tokenUsage ? JSON.stringify(result.tokenUsage) : null,
    runId,
  );
}

export function listRuns(db, { limit = 50, taskId = null } = {}) {
  const rows = taskId
    ? db.prepare("SELECT * FROM runs WHERE task_id = ? ORDER BY started_at DESC LIMIT ?").all(taskId, limit)
    : db.prepare("SELECT * FROM runs ORDER BY started_at DESC LIMIT ?").all(limit);
  return rows.map((row) => ({
    ...row,
    dryRun: Boolean(row.dry_run),
    tokenUsage: parseJson(row.token_usage_json, null),
  }));
}
