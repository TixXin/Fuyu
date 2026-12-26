import { randomUUID } from "node:crypto";
import { describeRestore } from "../../../../../../packages/plugin-base/src/host/data-file.mjs";
import { nextOccurrences, validateScheduleInput } from "../schedule.ts";
import { closeMissed, dueRuns, mayReopen, reopenEarly, stateAfterSave } from "./scheduleDue.mjs";
import { SCHEDULES_FILE, createScheduleStore, schedulesUnreadable } from "./scheduleStore.mjs";
import { actionError, pruneStaleTempFiles, tempPatternFor } from "./store.mjs";

export { SCHEDULES_FILE };
const MAX_SCHEDULES = 100;
const HEARTBEAT_MS = 60_000;
const GRACE_MS = 60_000;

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
  const store = createScheduleStore(dataDir, { now, log });
  const schedules = new Map();
  const running = new Set();
  const paused = new Set();
  let lastTickAt = null;
  let timer = null;
  let stopped = false;
  let unread = null;
  let opened = false;
  let heldSince = null;
  let opening = null;
  let unsaved = false;
  let persistChain = Promise.resolve();

  const saveNow = ({ last = false } = {}) => {
    const joined = [];
    const take = (items) => {
      for (const item of items) if (!schedules.has(item.id)) (schedules.set(item.id, item), joined.push(item.actionId));
    };
    unsaved = true;
    try {
      store.save(() => ({ lastTickAt, schedules: [...schedules.values()] }), stopped && !last ? null : take);
      unsaved = false;
    } finally {
      if (joined.length > 0 && !stopped) onChanged([...new Set(joined)]);
    }
  };

  const queue = (run) => {
    const step = persistChain.catch(() => undefined).then(run);
    persistChain = step;
    return step;
  };

  const persist = () => {
    if (unread) return Promise.resolve();
    const step = queue(() => saveNow());
    step.catch(() => timer ?? arm());
    return step;
  };

  const commit = (id, change) =>
    queue(() => {
      const before = new Map(schedules);
      const wasUnsaved = unsaved;
      const result = change();
      try {
        saveNow();
      } catch (error) {
        const joined = [...schedules].filter(([key]) => key !== id && !before.has(key));
        schedules.clear();
        for (const [key, item] of [...before, ...joined]) schedules.set(key, item);
        unsaved = wasUnsaved;
        throw error;
      }
      return result;
    });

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
    if (earliest === null && !unsaved && !mayReopen(schedules.values(), current)) return;
    const delay = earliest === null ? HEARTBEAT_MS : Math.min(Math.max(1, earliest - current), HEARTBEAT_MS);
    timer = setTimer(() => {
      timer = null;
      void tick();
    }, delay);
  };

  const execute = async (schedule, { scheduledAt, catchUp }) => {
    if (running.has(schedule.id)) return null;
    running.add(schedule.id);
    const currentEntry = schedules.get(schedule.id) ?? schedule;
    if (currentEntry.trigger.kind === "once" && scheduledAt !== null) Object.assign(currentEntry, { enabled: false, offBy: "run" });
    const runAt = now();
    const recordRun = (lastRun) => {
      const target = schedules.get(schedule.id) ?? schedule;
      target.lastRun = lastRun;
    };
    try {
      const result = await launch(schedule.actionId, { surface: "schedule", input: schedule.input ?? "", notifyOnFailure: schedule.notifyOnFailure });
      const state = result.state === "done" || result.state === "canceled" || result.state === "failed" ? result.state : "blocked";
      const error = state === "failed" ? result.error?.message ?? "action failed" : state === "blocked" ? blockedMessage(result) : null;
      const code = state === "failed" ? result.error?.code : undefined;
      recordRun({ at: runAt, scheduledAt, state, error, ...(code ? { code } : {}), catchUp });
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

  const skipPaused = () => {
    let resumed = false;
    for (const schedule of schedules.values()) {
      const record = records.get(schedule.actionId);
      if (record && (record.disabled || record.revoked)) paused.add(schedule.id);
      else if (record && paused.delete(schedule.id)) {
        schedule.updatedAt = now();
        resumed = true;
      }
    }
    return resumed;
  };

  const plan = (since, current, onTime = (due) => current - due <= GRACE_MS) => {
    const reopened = reopenEarly(schedules.values(), current);
    const runs = dueRuns(schedules.values(), { since, current, runnable: isActionRunnable, onTime });
    const closed = closeMissed(schedules.values(), { current, runs, running, known: (id) => records.has(id) });
    return { runs, changed: [...new Set([...reopened, ...closed])] };
  };

  const tick = async () => {
    if (stopped || unread) return;
    const current = now();
    const prevTick = lastTickAt;
    lastTickAt = current;
    const { runs, changed } = plan(prevTick, current);
    await persist().catch(() => undefined);
    for (const item of runs) {
      void execute(item.schedule, { scheduledAt: item.scheduledAt, catchUp: item.catchUp });
    }
    if (changed.length > 0) onChanged(changed);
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
      unread = held ?? schedulesUnreadable();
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
    skipPaused();
    const current = now();
    const prevTick = saved.lastTickAt;
    lastTickAt = current;
    const { runs } = plan(prevTick, current, (due) => wasUnread !== null && due >= heldSince && current - due <= GRACE_MS);
    await persist().catch(() => undefined);
    for (const item of runs) {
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
    const id = value.id ?? `sch_${randomUUID().replace(/-/g, "").slice(0, 12)}`;
    const current = now();
    const next = await commit(id, () => {
      const existing = schedules.get(id) ?? null;
      if (!existing && schedules.size >= MAX_SCHEDULES) {
        throw actionError("invalid", `at most ${MAX_SCHEDULES} schedules are allowed`);
      }
      const trigger =
        value.trigger.kind === "interval" && value.trigger.anchorAt === undefined
          ? { ...value.trigger, anchorAt: current }
          : value.trigger;
      const item = {
        id,
        actionId: value.actionId,
        ...stateAfterSave(existing, value.enabled, trigger, current),
        trigger,
        catchUpMissed: value.catchUpMissed,
        notifyOnFailure: value.notifyOnFailure,
        ...(value.input !== undefined ? { input: value.input } : {}),
        createdAt: existing?.createdAt ?? current,
        updatedAt: current,
        lastRun: existing?.lastRun ?? null,
      };
      schedules.set(id, item);
      return item;
    });
    skipPaused();
    arm();
    onChanged([next.actionId]);
    return entryOf(next, current);
  };

  const remove = async (id) => {
    if (typeof id !== "string" || !id) throw actionError("bad-params", "actions/v1.removeSchedule needs { id }");
    await ready();
    const existing = schedules.get(id);
    if (!existing) return { removed: false };
    await commit(id, () => schedules.delete(id));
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
    const resumed = skipPaused();
    const changed = opened && !unread ? plan(lastTickAt, now()).changed : [];
    if (resumed || changed.length > 0) void persist().catch(() => undefined);
    arm();
  };

  const stop = () => {
    stopped = true;
    clearScheduledTimer();
    if (!unsaved || unread) return;
    try {
      saveNow({ last: true });
    } catch (error) {
      log(`could not save schedules: ${error?.message ?? error}`);
    }
  };

  return { start, stop, tick, resync, list, save, remove, removeByAction, runNow };
}
