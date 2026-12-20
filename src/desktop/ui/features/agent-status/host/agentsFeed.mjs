export const CHANGE_SETTLE_MS = 150;

export function changedEvent(answer) {
  const sessions = Array.isArray(answer?.sessions) ? answer.sessions : [];
  const others = Array.isArray(answer?.others) ? answer.others : [];
  let running = 0;
  let waiting = 0;
  let failed = 0;
  for (const item of [...sessions, ...others]) {
    if (item?.phase === "running") running += 1;
    else if (item?.phase === "waiting") waiting += 1;
    else if (item?.phase === "failed") failed += 1;
  }
  return { count: sessions.length + others.length, running, waiting, failed };
}

export function changeKey(answer) {
  const sessions = Array.isArray(answer?.sessions) ? answer.sessions : [];
  const others = Array.isArray(answer?.others) ? answer.others : [];
  return JSON.stringify([
    sessions.map((item) => [
      item?.key ?? "",
      item?.provider ?? "",
      item?.sessionId ?? "",
      item?.title ?? null,
      item?.cwd ?? null,
      item?.phase ?? "",
      item?.light ?? "",
      item?.remoteHost ?? null,
      item?.listed !== false,
      item?.unseen === true,
      item?.compacting === true,
      item?.lastReply ?? null,
      item?.turnStartedAt ?? null,
      item?.failureReason ?? null,
      item?.model ?? null,
    ]),
    others.map((item) => [item?.id ?? "", item?.name ?? "", item?.phase ?? ""]),
    Array.isArray(answer?.hiddenProviders) ? answer.hiddenProviders : [],
  ]);
}

export function activityKey(answer) {
  const sessions = Array.isArray(answer?.sessions) ? answer.sessions : [];
  return JSON.stringify(
    sessions.map((item) => [
      item?.key ?? "",
      item?.phase ?? "",
      item?.light ?? "",
      item?.activityKind ?? null,
    ]),
  );
}

export function createAgentsFeed({ read, emit, emitActivity, settleMs = CHANGE_SETTLE_MS, schedule: scheduleFn }) {
  let cancelTimer = null;
  let reading = false;
  let again = false;
  let last = null;
  let lastActivity = null;
  let epoch = 0;
  let changedActive = false;
  let activityActive = false;
  let stopped = false;

  const isActive = () => changedActive || activityActive;

  const runTimer = scheduleFn ?? ((fn, ms) => {
    const id = setTimeout(fn, ms);
    id.unref?.();
    return () => clearTimeout(id);
  });

  const schedule = () => {
    if (stopped || !isActive() || cancelTimer) return;
    cancelTimer = runTimer(flush, settleMs);
  };

  async function flush() {
    cancelTimer = null;
    if (stopped || !isActive()) return;
    if (reading) {
      again = true;
      return;
    }
    const runEpoch = epoch;
    reading = true;
    try {
      const state = await read();
      if (stopped || !isActive() || runEpoch !== epoch) return;
      const summary = changedEvent(state);
      if (changedActive) {
        const key = changeKey(state);
        if (key !== last) {
          last = key;
          emit(summary);
        }
      }
      if (activityActive) {
        const akey = activityKey(state);
        if (akey !== lastActivity) {
          lastActivity = akey;
          emitActivity?.(summary);
        }
      }
    } catch {
      return;
    } finally {
      reading = false;
      if (again) {
        again = false;
        schedule();
      }
    }
  }

  function resetIfIdle() {
    if (isActive()) return;
    cancelTimer?.();
    cancelTimer = null;
    again = false;
  }

  return {
    signal: schedule,
    setActive: (next) => {
      const on = next === true;
      if (on === changedActive) return;
      changedActive = on;
      epoch += 1;
      if (!changedActive) last = null;
      resetIfIdle();
    },
    setActivityActive: (next) => {
      const on = next === true;
      if (on === activityActive) return;
      activityActive = on;
      epoch += 1;
      if (!activityActive) lastActivity = null;
      resetIfIdle();
    },
    stop: () => {
      stopped = true;
      changedActive = false;
      activityActive = false;
      epoch += 1;
      cancelTimer?.();
      cancelTimer = null;
      again = false;
    },
  };
}
