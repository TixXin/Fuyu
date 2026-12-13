import { mkdirSync, readFileSync, writeFileSync } from "node:fs";
import { dirname, join } from "node:path";
import { timersV1 } from "@fuyu/plugin-services";

const SESSIONS_FILE = "focus-sessions.json";
const MIN_FOCUS_MINUTES = 5;
const MAX_FOCUS_MINUTES = 120;

export function clampFocusMinutes(minutes) {
  if (typeof minutes !== "number" || !Number.isFinite(minutes)) return 25;
  return Math.max(MIN_FOCUS_MINUTES, Math.min(MAX_FOCUS_MINUTES, Math.round(minutes)));
}

export function focusedMinutes(timer, at, limit) {
  const elapsedMs = timer.elapsedMs + (timer.runningSince === null ? 0 : Math.max(0, at - timer.runningSince));
  return Math.max(0, Math.min(limit, Math.floor(elapsedMs / 60_000)));
}

function readSessions(filePath) {
  if (!filePath) return new Map();
  try {
    const raw = JSON.parse(readFileSync(filePath, "utf8"));
    if (!raw || typeof raw !== "object" || Array.isArray(raw)) return new Map();
    const map = new Map();
    for (const [timerId, entry] of Object.entries(raw)) {
      if (
        timerId &&
        entry &&
        typeof entry === "object" &&
        typeof entry.todoId === "string" &&
        entry.todoId &&
        typeof entry.minutes === "number" &&
        Number.isFinite(entry.minutes)
      ) {
        map.set(timerId, { todoId: entry.todoId, minutes: clampFocusMinutes(entry.minutes) });
      }
    }
    return map;
  } catch {
    return new Map();
  }
}

function writeSessions(filePath, sessions) {
  if (!filePath) return;
  try {
    mkdirSync(dirname(filePath), { recursive: true });
    writeFileSync(filePath, JSON.stringify(Object.fromEntries(sessions)), "utf8");
  } catch {
    return;
  }
}

export function createHostFocusTracker({ timers, creditFocus, dataDir }) {
  const filePath = dataDir ? join(dataDir, SESSIONS_FILE) : null;
  const sessions = readSessions(filePath);
  const starting = new Map();
  const earlyDueIds = new Set();
  let starts = 0;

  const persist = () => writeSessions(filePath, sessions);
  const removeTimer = (id) => Promise.resolve(timers.remove({ id })).then(() => undefined, () => undefined);
  const credit = (todoId, minutes, kind) => Promise.resolve(creditFocus(todoId, minutes, kind)).catch(() => undefined);

  const stopDue = timers.on("due", ({ timer }) => {
    const session = sessions.get(timer.id);
    if (!session) {
      if (starting.size > 0) earlyDueIds.add(timer.id);
      return;
    }
    sessions.delete(timer.id);
    persist();
    void credit(session.todoId, session.minutes, "due");
  });

  async function stopSessions(todoId, reason) {
    const stopped = [...sessions].filter(([, session]) => session.todoId === todoId);
    if (stopped.length === 0) return;
    for (const [id] of stopped) sessions.delete(id);
    persist();
    const listed = reason === "removed" ? null : await Promise.resolve(timers.list()).catch(() => null);
    for (const [id, session] of stopped) {
      const timer = listed?.timers?.find((item) => item.id === id);
      const minutes = timer && listed ? focusedMinutes(timer, listed.at, session.minutes) : 0;
      if (minutes > 0) await credit(todoId, minutes, "stopped");
      await removeTimer(id);
    }
  }

  async function startFocus(todoId, rawMinutes) {
    if (typeof todoId !== "string" || !todoId) return null;
    const minutes = clampFocusMinutes(rawMinutes);
    const token = ++starts;
    starting.set(todoId, token);
    try {
      await stopSessions(todoId, "removed");
      const started = await timers.start({ kind: "countdown", durationMs: minutes * 60_000 });
      const timer = started?.timer;
      if (!timer?.id) return null;
      if (starting.get(todoId) !== token) {
        earlyDueIds.delete(timer.id);
        await removeTimer(timer.id);
        return null;
      }
      if (earlyDueIds.delete(timer.id) || timer.alerted) {
        await credit(todoId, minutes, "due");
        return timer.id;
      }
      sessions.set(timer.id, { todoId, minutes });
      persist();
      return timer.id;
    } catch {
      return null;
    } finally {
      if (starting.get(todoId) === token) starting.delete(todoId);
      if (starting.size === 0) earlyDueIds.clear();
    }
  }

  function stopFocus(todoId, reason = "stopped") {
    if (typeof todoId !== "string" || !todoId) return Promise.resolve();
    starting.delete(todoId);
    const normalized = reason === "completed" || reason === "removed" ? reason : "stopped";
    return stopSessions(todoId, normalized);
  }

  async function reconcile() {
    if (sessions.size === 0) return;
    const listed = await Promise.resolve(timers.list()).catch(() => null);
    if (!listed || !Array.isArray(listed.timers)) return;
    let changed = false;
    for (const [id, session] of [...sessions]) {
      const timer = listed.timers.find((item) => item.id === id);
      if (!timer) {
        sessions.delete(id);
        changed = true;
      } else if (timer.alerted) {
        sessions.delete(id);
        changed = true;
        await credit(session.todoId, session.minutes, "due");
      }
    }
    if (changed) persist();
  }

  function handleEvent(payload) {
    if (!payload || typeof payload !== "object") return;
    if (payload.action === "start") {
      void startFocus(payload.todoId, payload.minutes);
    } else if (payload.action === "stop") {
      void stopFocus(payload.todoId, payload.reason);
    }
  }

  function dispose() {
    sessions.clear();
    starting.clear();
    earlyDueIds.clear();
    if (typeof stopDue === "function") void Promise.resolve(stopDue()).catch(() => undefined);
  }

  return { startFocus, stopFocus, reconcile, handleEvent, dispose, activeCount: () => sessions.size };
}

export function attachTodoFocusTimer(ctx) {
  const timers = ctx.services.get(timersV1);
  const tracker = createHostFocusTracker({
    timers,
    dataDir: ctx.dataDir,
    creditFocus: (todoId, minutes, kind) =>
      ctx.rust.call("todos.creditFocus", { todoId, minutes, kind }).catch(() => undefined),
  });
  ctx.inject([timersV1.name], () => {
    void tracker.reconcile();
  });
  const stopRust = typeof ctx.rust?.on === "function" ? ctx.rust.on("todos.focus", (payload) => tracker.handleEvent(payload)) : null;
  ctx.on("dispose", () => {
    if (typeof stopRust === "function") stopRust();
    tracker.dispose();
  });
  return tracker;
}
