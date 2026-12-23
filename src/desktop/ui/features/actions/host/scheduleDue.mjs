import { latestDueBefore, offByAfterSave } from "../schedule.ts";

const LOOK_AGAIN_MS = 24 * 60 * 60_000;

const baselineOf = ({ lastRun, updatedAt }, tick) => Math.max(lastRun?.scheduledAt ?? 0, lastRun?.at ?? 0, updatedAt, tick ?? 0);

export function dueRuns(schedules, { since, current, runnable, onTime }) {
  const runs = [];
  for (const schedule of schedules) {
    if (!schedule.enabled || !runnable(schedule.actionId)) continue;
    const due = latestDueBefore(schedule.trigger, baselineOf(schedule, since), current);
    if (due === null) continue;
    const late = !onTime(due);
    if (!late || schedule.catchUpMissed) runs.push({ schedule, scheduledAt: due, catchUp: late });
  }
  return runs;
}

const passed = (trigger, current) => trigger.kind === "once" && trigger.runAt <= current;

const ranAt = (schedule, runAt) => schedule?.lastRun?.scheduledAt === runAt || (schedule?.offBy === "run" && schedule.trigger.runAt === runAt);

const offByClock = ({ enabled, offBy, trigger }) => !enabled && offBy === "missed" && trigger.kind === "once";

function offWhenPassed(before, trigger, current) {
  if (!passed(trigger, current)) return null;
  return { enabled: false, offBy: ranAt(before, trigger.runAt) ? "run" : "missed" };
}

export function stateAfterSave(before, enabled, trigger, current) {
  const off = enabled ? offWhenPassed(before, trigger, current) : null;
  if (off) return off;
  const offBy = offByAfterSave(before, enabled);
  return offBy ? { enabled, offBy: offBy === "missed" && !passed(trigger, current) ? "user" : offBy } : { enabled };
}

export function reopenEarly(schedules, current) {
  const reopened = [];
  for (const schedule of schedules) {
    if (!offByClock(schedule) || passed(schedule.trigger, current)) continue;
    schedule.enabled = true;
    delete schedule.offBy;
    schedule.updatedAt = Math.min(schedule.updatedAt, current);
    reopened.push(schedule.actionId);
  }
  return reopened;
}

export const mayReopen = (schedules, current) => [...schedules].some((schedule) => offByClock(schedule) && current - schedule.trigger.runAt < LOOK_AGAIN_MS);

export function closeMissed(schedules, { current, runs, running, known }) {
  const waiting = new Set(runs.map((run) => run.schedule.id));
  const closed = [];
  for (const schedule of schedules) {
    if (!schedule.enabled || waiting.has(schedule.id) || running.has(schedule.id) || !known(schedule.actionId)) continue;
    const off = offWhenPassed(schedule, schedule.trigger, current);
    if (!off) continue;
    Object.assign(schedule, off);
    closed.push(schedule.actionId);
  }
  return closed;
}
