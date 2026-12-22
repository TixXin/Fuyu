import { randomUUID } from "node:crypto";
import { join } from "node:path";
import { describeRestore, readDataFile, writeDataFile } from "../../../../../../packages/plugin-base/src/host/data-file.mjs";
import { latestDueBefore, nextOccurrences, validateScheduleInput } from "../schedule.ts";
import { actionError, pruneStaleTempFiles, serialize, tempPatternFor } from "./store.mjs";

export const SCHEDULES_FILE = "schedules.json";
const MAX_SCHEDULES = 100;
const HEARTBEAT_MS = 60_000;
const GRACE_MS = 60_000;

function normalizeLastRun(raw) {
  if (!raw || typeof raw !== "object" || Array.isArray(raw)) return null;
  if (typeof raw.at !== "number" || !Number.isFinite(raw.at)) return null;
  const state = raw.state === "done" || raw.state === "failed" || raw.state === "canceled" || raw.state === "blocked" ? raw.state : "failed";
  const scheduledAt = typeof raw.scheduledAt === "number" && Number.isFinite(raw.scheduledAt) ? raw.scheduledAt : null;
  return {
    at: raw.at,
    scheduledAt,
    state,
    error: typeof raw.error === "string" ? raw.error : null,
    catchUp: raw.catchUp === true,
  };
}

function normalizeStoredSchedule(raw) {
  const checked = validateScheduleInput(raw);
  if (!checked.ok || !checked.value.id) return null;
  const now = Date.now();
  const createdAt = typeof raw.createdAt === "number" && Number.isFinite(raw.createdAt) ? raw.createdAt : now;
  const updatedAt = typeof raw.updatedAt === "number" && Number.isFinite(raw.updatedAt) ? raw.updatedAt : createdAt;
  return {
    ...checked.value,
    id: checked.value.id,
    createdAt,
    updatedAt,
    lastRun: normalizeLastRun(raw.lastRun),
  };
}

function parseSchedules(raw) {
  if (!Array.isArray(raw?.schedules)) throw new Error("it has no list of schedules");
  return {
    version: 1,
    lastTickAt: typeof raw.lastTickAt === "number" && Number.isFinite(raw.lastTickAt) ? raw.lastTickAt : null,
    schedules: raw.schedules.map(normalizeStoredSchedule).filter(Boolean),
  };
}

export function createScheduleStore(dataDir, now = Date.now) {
  const file = join(dataDir, SCHEDULES_FILE);
  let rev = null;
  const read = () => {
    const found = readDataFile(file, parseSchedules, { now });
    rev = found.rev;
    return found;
  };
  const write = (data) => {
    rev = writeDataFile(file, serialize({ version: 1, lastTickAt: data.lastTickAt ?? null, schedules: data.schedules }), parseSchedules, { now, rev });
  };
  return { file, read, write };
}

function blockedMessage(result) {
  if (result.state === "needs-confirm") return "needs confirmation before scheduled run";
  if (result.state === "needs-secrets") return `missing secrets: ${(result.secrets ?? []).join(", ")}`;
  if (result.state === "needs-params") return "needs parameters before scheduled run";
  return result.state;
}

export function createActionScheduler({
  dataDir,
  records,
  gate = async () => undefined,
  launch,
  emitRun,
  onChanged,
  log = () => {},
  now = () => Date.now(),
  setTimer = setTimeout,
  clearTimer = clearTimeout,
}) {
  const store = createScheduleStore(dataDir, now);
  const schedules = new Map();
  const running = new Set();
  let lastTickAt = null;
  let timer = null;
  let stopped = false;
  let unread = null;
  let opened = false;
  let heldSince = null;
  let opening = null;
  let persistChain = Promise.resolve();

  const persist = () => {
    if (unread) return Promise.resolve();
    const snapshot = { lastTickAt, schedules: [...schedules.values()].map((item) => structuredClone(item)) };
    const step = persistChain.catch(() => undefined).then(() => store.write(snapshot));
    persistChain = step;
    return step;
  };

  const isActionRunnable = (actionId) => {
    const record = records.get(actionId);
    return Boolean(record && record.available && !record.disabled && !record.revoked);
  };

  const entryOf = (schedule, atMs = now()) => {
    const actionAvailable = isActionRunnable(schedule.actionId);
    const nextRuns = schedule.enabled && actionAvailable ? nextOccurrences(schedule.trigger, atMs, 3) : [];
    return { ...structuredClone(schedule), nextRuns, actionAvailable };
  };

  const clearScheduledTimer = () => {
    if (timer !== null) {
      clearTimer(timer);
      timer = null;
    }
  };

  const arm = () => {
    clearScheduledTimer();
    if (stopped) return;
    if (unread) {
      timer = setTimer(() => {
        timer = null;
        void start();
      }, HEARTBEAT_MS);
      return;
    }
    const current = now();
    let earliest = null;
    for (const schedule of schedules.values()) {
      if (!schedule.enabled || !isActionRunnable(schedule.actionId)) continue;
      const next = nextOccurrences(schedule.trigger, current, 1)[0];
      if (next !== undefined && (earliest === null || next < earliest)) earliest = next;
    }
    if (earliest === null) return;
    const delay = Math.min(Math.max(1, earliest - current), HEARTBEAT_MS);
    timer = setTimer(() => {
      timer = null;
      void tick();
    }, delay);
  };

  const execute = async (schedule, { scheduledAt, catchUp }) => {
    if (running.has(schedule.id)) return null;
    running.add(schedule.id);
    const currentEntry = schedules.get(schedule.id) ?? schedule;
    if (currentEntry.trigger.kind === "once" && scheduledAt !== null) currentEntry.enabled = false;
    const runAt = now();
    const recordRun = (lastRun) => {
      const target = schedules.get(schedule.id) ?? schedule;
      target.lastRun = lastRun;
    };
    try {
      const result = await launch(schedule.actionId, { surface: "schedule", input: schedule.input ?? "", notifyOnFailure: schedule.notifyOnFailure });
      const state = result.state === "done" || result.state === "canceled" || result.state === "failed" ? result.state : "blocked";
      const error = state === "failed" ? result.error?.message ?? "action failed" : state === "blocked" ? blockedMessage(result) : null;
      recordRun({ at: runAt, scheduledAt, state, error, catchUp });
      await persist().catch((cause) => log(`could not save schedules: ${cause?.message ?? cause}`));
      onChanged([schedule.actionId]);
      arm();
      return result;
    } catch (error) {
      const message = error instanceof Error ? error.message : String(error);
      const code = typeof error?.code === "string" ? error.code : "failed";
      recordRun({ at: runAt, scheduledAt, state: "failed", error: message, catchUp });
      if (schedule.notifyOnFailure) {
        const runId = `schedule-${randomUUID()}`;
        emitRun?.({
          runId,
          actionId: schedule.actionId,
          surface: "schedule",
          state: "failed",
          notifyOnFailure: true,
          result: { runId, actionId: schedule.actionId, state: "failed", output: null, shown: [], ai: null, error: { step: 0, type: "schedule", code, message } },
        });
      }
      await persist().catch((cause) => log(`could not save schedules: ${cause?.message ?? cause}`));
      onChanged([schedule.actionId]);
      arm();
      return { runId: "schedule-err", actionId: schedule.actionId, state: "failed", output: null, shown: [], ai: null, error: { step: 0, type: "schedule", code, message } };
    } finally {
      running.delete(schedule.id);
    }
  };

  const baselineOf = (schedule, fallbackTick) => {
    const lastScheduled = schedule.lastRun?.scheduledAt ?? 0;
    const lastAt = schedule.lastRun?.at ?? 0;
    const tickBase = fallbackTick ?? 0;
    return Math.max(lastScheduled, lastAt, schedule.updatedAt, tickBase);
  };

  const tick = async () => {
    if (stopped || unread) return;
    const current = now();
    const prevTick = lastTickAt;
    lastTickAt = current;
    const toRun = [];
    for (const schedule of schedules.values()) {
      if (!schedule.enabled || !isActionRunnable(schedule.actionId)) continue;
      const due = latestDueBefore(schedule.trigger, baselineOf(schedule, prevTick), current);
      if (due === null) continue;
      const late = current - due > GRACE_MS;
      if (!late || schedule.catchUpMissed) {
        toRun.push({ schedule, scheduledAt: due, catchUp: late });
      }
    }
    await persist().catch(() => undefined);
    for (const item of toRun) {
      void execute(item.schedule, { scheduledAt: item.scheduledAt, catchUp: item.catchUp });
    }
    arm();
  };

  const open = async () => {
    if (opened || stopped) return;
    await pruneStaleTempFiles(dataDir, tempPatternFor(SCHEDULES_FILE), { now }).catch(() => undefined);
    if (opened || stopped) return;
    heldSince ??= now();
    const held = await gate().then(() => null, (error) => error);
    if (opened || stopped) return;
    const found = held ? null : store.read();
    const wasUnread = unread;
    if (held || found.state === "unreadable") {
      unread = held ?? actionError("schedules-unreadable", "the saved schedules could not be read, so nothing was changed; try again in a minute");
      if (!held && wasUnread?.code !== unread.code) log(`could not read ${store.file}, leaving it alone and trying again: ${found.problem?.message ?? found.problem}`);
      arm();
      return;
    }
    opened = true;
    unread = null;
    if (found.problem) log(describeRestore(store.file, found));
    const saved = found.value ?? { lastTickAt: null, schedules: [] };
    schedules.clear();
    for (const item of saved.schedules) schedules.set(item.id, item);
    const current = now();
    const prevTick = saved.lastTickAt;
    lastTickAt = current;
    const catchUps = [];
    for (const schedule of schedules.values()) {
      if (!schedule.enabled || !isActionRunnable(schedule.actionId)) continue;
      const baseline = Math.max(schedule.lastRun?.scheduledAt ?? 0, schedule.lastRun?.at ?? 0, schedule.updatedAt, prevTick ?? 0);
      const due = latestDueBefore(schedule.trigger, baseline, current);
      if (due === null) continue;
      const onTime = wasUnread !== null && due >= heldSince && current - due <= GRACE_MS;
      if (onTime || schedule.catchUpMissed) catchUps.push({ schedule, scheduledAt: due, catchUp: !onTime });
    }
    await persist().catch(() => undefined);
    for (const item of catchUps) {
      void execute(item.schedule, { scheduledAt: item.scheduledAt, catchUp: item.catchUp });
    }
    arm();
    if (wasUnread) onChanged([...new Set(saved.schedules.map((item) => item.actionId))]);
  };

  const start = () => {
    if (opened || stopped) return Promise.resolve();
    if (!opening) {
      const run = (async () => {
        try {
          await open();
        } finally {
          if (opening === run) opening = null;
        }
      })();
      opening = run;
    }
    return opening;
  };

  const assertRead = () => {
    if (unread) throw unread;
  };

  const ready = async () => {
    if (unread) await start();
    assertRead();
  };

  const list = () => {
    assertRead();
    const current = now();
    return [...schedules.values()].map((item) => entryOf(item, current));
  };

  const save = async (raw) => {
    const checked = validateScheduleInput(raw);
    if (!checked.ok) {
      throw actionError(
        "invalid",
        `the schedule is not valid: ${checked.errors.map((e) => `${e.path || "(schedule)"} ${e.message}`).join("; ")}`,
        { errors: checked.errors },
      );
    }
    await ready();
    const value = checked.value;
    if (!records.has(value.actionId)) {
      throw actionError("not-found", `there is no action ${value.actionId}`);
    }
    const existing = value.id ? schedules.get(value.id) ?? null : null;
    if (!existing && schedules.size >= MAX_SCHEDULES) {
      throw actionError("invalid", `at most ${MAX_SCHEDULES} schedules are allowed`);
    }
    const current = now();
    const trigger =
      value.trigger.kind === "interval" && value.trigger.anchorAt === undefined
        ? { ...value.trigger, anchorAt: current }
        : value.trigger;
    const id = existing?.id ?? value.id ?? `sch_${randomUUID().replace(/-/g, "").slice(0, 12)}`;
    const next = {
      id,
      actionId: value.actionId,
      enabled: value.enabled,
      trigger,
      catchUpMissed: value.catchUpMissed,
      notifyOnFailure: value.notifyOnFailure,
      ...(value.input !== undefined ? { input: value.input } : {}),
      createdAt: existing?.createdAt ?? current,
      updatedAt: current,
      lastRun: existing?.lastRun ?? null,
    };
    schedules.set(id, next);
    await persist();
    arm();
    onChanged([next.actionId]);
    return entryOf(next, current);
  };

  const remove = async (id) => {
    if (typeof id !== "string" || !id) throw actionError("bad-params", "actions/v1.removeSchedule needs { id }");
    await ready();
    const existing = schedules.get(id);
    if (!existing) return { removed: false };
    schedules.delete(id);
    await persist();
    arm();
    onChanged([existing.actionId]);
    return { removed: true };
  };

  const removeByAction = async (actionId) => {
    let changedAny = false;
    for (const [id, item] of schedules) {
      if (item.actionId === actionId) {
        schedules.delete(id);
        changedAny = true;
      }
    }
    if (!changedAny) return;
    await persist().catch(() => undefined);
    arm();
  };

  const runNow = async (id) => {
    if (typeof id !== "string" || !id) throw actionError("bad-params", "actions/v1.runSchedule needs { id }");
    await ready();
    const schedule = schedules.get(id);
    if (!schedule) throw actionError("not-found", `there is no schedule ${id}`);
    if (running.has(id)) throw actionError("busy", `the schedule ${id} is already running`);
    return execute(schedule, { scheduledAt: null, catchUp: false });
  };

  const resync = () => {
    arm();
  };

  const stop = () => {
    stopped = true;
    clearScheduledTimer();
  };

  return { start, stop, tick, resync, list, save, remove, removeByAction, runNow };
}
