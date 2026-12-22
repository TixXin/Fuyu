import { join } from "node:path";
import { timersV1 } from "@fuyu/plugin-services";
import { isRefusedWrite, readDataFile, writeDataFile } from "../../../../../../packages/plugin-base/src/host/data-file.mjs";

const SESSIONS_FILE = "focus-sessions.json";
const MIN_FOCUS_MINUTES = 5;
const MAX_FOCUS_MINUTES = 120;
export const FOCUS_RETRY_MS = 60_000;

export function clampFocusMinutes(minutes) {
  if (typeof minutes !== "number" || !Number.isFinite(minutes)) return 25;
  return Math.max(MIN_FOCUS_MINUTES, Math.min(MAX_FOCUS_MINUTES, Math.round(minutes)));
}

export function focusedMinutes(timer, at, limit) {
  const elapsedMs = timer.elapsedMs + (timer.runningSince === null ? 0 : Math.max(0, at - timer.runningSince));
  return Math.max(0, Math.min(limit, Math.floor(elapsedMs / 60_000)));
}

function parseSessions(raw) {
  if (!raw || typeof raw !== "object" || Array.isArray(raw)) throw new Error("it is not a list of focus sessions");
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
}

export function createHostFocusTracker({ timers, creditFocus, dataDir, setTimer, clearTimer }) {
  const filePath = dataDir ? join(dataDir, SESSIONS_FILE) : null;
  const sessions = new Map();
  const seen = new Set();
  let unread = false;
  let dirty = false;
  let rev = null;
  let retry = null;
  let disposed = false;
  let recovering = false;
  let activeReconcile = null;
  let queuedScope = undefined;
  const starting = new Map();
  const earlyDueIds = new Set();
  let starts = 0;

  const scheduleTimer =
    setTimer ??
    ((run, ms) => {
      const handle = setTimeout(run, ms);
      handle?.unref?.();
      return () => clearTimeout(handle);
    });
  const cancelTimer =
    clearTimer ??
    ((off) => {
      if (typeof off === "function") off();
      else if (off != null) clearTimeout(off);
    });

  const clearRetry = () => {
    if (retry !== null) {
      const current = retry;
      retry = null;
      cancelTimer(current);
    }
  };
  const armRetry = () => {
    if (disposed || !(unread || dirty) || retry !== null) return;
    retry = scheduleTimer(() => {
      retry = null;
      if (unread) recover();
      else if (dirty) flush();
    }, FOCUS_RETRY_MS);
  };

  const flush = () => {
    if (!filePath || unread) return false;
    try {
      rev = writeDataFile(filePath, JSON.stringify(Object.fromEntries(sessions)), parseSessions, { rev });
      dirty = false;
      return true;
    } catch (error) {
      if (isRefusedWrite(error)) unread = true;
      dirty = true;
      armRetry();
      return false;
    }
  };

  function recover({ settle = true } = {}) {
    if (!unread || !filePath || recovering) return false;
    recovering = true;
    try {
      const found = readDataFile(filePath, parseSessions);
      if (found.state === "unreadable") {
        armRetry();
        return false;
      }
      clearRetry();
      unread = false;
      rev = found.rev;
      const merged = new Set();
      for (const [id, session] of found.value ?? []) {
        if (!seen.has(id)) {
          sessions.set(id, session);
          merged.add(id);
        }
        seen.add(id);
      }
      if (dirty) flush();
      if (settle && !disposed && merged.size > 0) void reconcile(merged);
      return true;
    } finally {
      recovering = false;
    }
  }

  if (filePath) {
    const initial = readDataFile(filePath, parseSessions);
    rev = initial.rev;
    for (const [id, session] of initial.value ?? []) {
      sessions.set(id, session);
      seen.add(id);
    }
    if (initial.state === "unreadable") {
      unread = true;
      armRetry();
    }
  }

  const persist = () => {
    if (disposed) return;
    dirty = true;
    if (unread) recover();
    else flush();
  };
  const removeTimer = (id) => Promise.resolve(timers.remove({ id })).then(() => undefined, () => undefined);
  const credit = (todoId, minutes, kind) => Promise.resolve(creditFocus(todoId, minutes, kind)).catch(() => undefined);

  const stopDue = timers.on("due", ({ timer }) => {
    recover();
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
    recover();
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
      seen.add(timer.id);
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

  async function runReconcile(scope) {
    const ids = scope === null ? [...sessions.keys()] : [...scope].filter((id) => sessions.has(id));
    if (ids.length === 0) return;
    const listed = await Promise.resolve(timers.list()).catch(() => null);
    if (disposed || !listed || !Array.isArray(listed.timers)) return;
    const timerOf = new Map(listed.timers.map((timer) => [timer.id, timer]));
    const gone = ids.filter((id) => !timerOf.has(id) && sessions.delete(id));
    if (gone.length > 0) persist();
    for (const id of ids) {
      const session = sessions.get(id);
      if (!session || !timerOf.get(id)?.alerted) continue;
      sessions.delete(id);
      persist();
      await credit(session.todoId, session.minutes, "due");
      if (disposed) return;
    }
  }

  function reconcile(onlyIds = null) {
    recover({ settle: false });
    if (activeReconcile) {
      queuedScope = queuedScope === null || onlyIds === null ? null : new Set([...(queuedScope ?? []), ...onlyIds]);
      return activeReconcile;
    }
    activeReconcile = (async () => {
      let nextScope = onlyIds;
      try {
        while (nextScope !== undefined && !disposed) {
          queuedScope = undefined;
          await runReconcile(nextScope);
          nextScope = queuedScope;
        }
      } finally {
        activeReconcile = null;
        queuedScope = undefined;
      }
    })();
    return activeReconcile;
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
    disposed = true;
    clearRetry();
    if (unread) recover({ settle: false });
    else if (dirty) flush();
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
    setTimer: typeof ctx.setTimeout === "function" ? (run, ms) => ctx.setTimeout(run, ms) : undefined,
    clearTimer: typeof ctx.setTimeout === "function" ? (off) => void off?.() : undefined,
    creditFocus: (todoId, minutes, kind) =>
      ctx.rust.call("todos.creditFocus", { todoId, minutes, kind }).catch(() => undefined),
  });
  ctx.inject([timersV1.name], () => {
    void tracker.reconcile();
  });
  const stopRust = typeof ctx.rust?.on === "function" ? ctx.rust.on("todos.focus", (payload) => tracker.handleEvent(payload)) : null;
  const stopAll = () => {
    if (typeof stopRust === "function") stopRust();
    tracker.dispose();
  };
  if (typeof ctx.effect === "function") ctx.effect(() => stopAll, "todos.focusTimer");
  else if (typeof ctx.on === "function") ctx.on("dispose", stopAll);
  return tracker;
}
