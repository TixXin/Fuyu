import { kernelCountdownsV1 } from "../../plugin-kernel/host/countdownsHost.mjs";
import { isShown, paused, remainingOf } from "../timers.ts";

const ANSWER_MS = 3000;
const RETRY_MS = [1000, 5000, 30_000, 60_000];
export const FINAL_CODES = new Set(["peer-gone", "forbidden", "bad-params", "no-method", "inactive"]);

export function upcomingOf(timers) {
  return timers
    .filter((timer) => timer.kind === "countdown" && timer.runningSince !== null && !timer.alerted && isShown(timer))
    .map(({ id, durationMs, elapsedMs, runningSince }) => ({ id, durationMs, dueAt: runningSince + durationMs - elapsedMs }));
}

export function mergeRecords(timers, records) {
  let next = timers;
  for (const record of records) {
    const timer = next.find((entry) => entry.id === record.id && entry.kind === "countdown");
    if (!timer) continue;
    let merged = timer;
    if (record.outcome === "removed") merged = null;
    else if (record.outcome === "rung" && !timer.alerted && timer.durationMs <= record.durationMs) {
      merged = { ...timer, durationMs: record.durationMs, elapsedMs: record.durationMs, runningSince: null, alerted: true };
    } else if (record.outcome === "snoozed" && timer.durationMs < record.durationMs) {
      const stopped = remainingOf(timer, record.dueAt) === 0 ? paused(timer, record.dueAt) : timer;
      merged = { ...stopped, durationMs: record.durationMs, elapsedMs: stopped.durationMs, runningSince: record.dueAt - (record.durationMs - stopped.durationMs), alerted: false };
    }
    if (merged !== timer) next = next.flatMap((entry) => (entry !== timer ? [entry] : merged ? [merged] : []));
  }
  return next;
}

export function createStandby(ctx, { logger, timers, take, ready }) {
  let kernel = null;
  let told = null;
  let merged = [];
  let turn = 0;
  let retry = null;
  let checkedIn = false;
  let patience = ctx.setTimeout(checkIn, ANSWER_MS);

  function checkIn() {
    if (patience) void patience();
    patience = null;
    if (checkedIn) return;
    checkedIn = true;
    ready();
  }

  function tell(failures = 0) {
    if (!kernel) return;
    const asked = kernel;
    const upcoming = upcomingOf(timers());
    const key = JSON.stringify(upcoming);
    if (key === told && merged.length === 0) return;
    told = key;
    const acked = merged;
    const mine = ++turn;
    if (retry) void retry();
    retry = null;
    void asked.standby({ timers: upcoming, merged: acked }).then(
      (records) => {
        if (asked !== kernel) return;
        merged = merged.filter((id) => !acked.includes(id));
        const fresh = Array.isArray(records) ? records.filter((record) => !merged.includes(record.id)) : [];
        if (fresh.length > 0 && take(fresh)) merged = [...merged, ...fresh.map((record) => record.id)];
        checkIn();
        if (merged.length > 0) tell();
      },
      (error) => {
        if (asked !== kernel) return;
        checkIn();
        if (mine !== turn || FINAL_CODES.has(error?.code)) return;
        logger.warn(`could not tell Fuyu which countdowns are running, trying again: ${error?.message ?? error}`);
        told = null;
        retry = ctx.setTimeout(() => {
          retry = null;
          tell(failures + 1);
        }, RETRY_MS[Math.min(failures, RETRY_MS.length - 1)]);
      },
    ).catch(() => null);
  }

  ctx.inject([kernelCountdownsV1.name], (inner) => {
    kernel = inner.services.get(kernelCountdownsV1);
    told = null;
    inner.effect(() => () => {
      kernel = null;
    }, "timer.standby");
    tell();
  });

  return { tell, checkedIn: () => checkedIn };
}
