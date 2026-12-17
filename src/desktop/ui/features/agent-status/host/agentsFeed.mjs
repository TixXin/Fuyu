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

export function createAgentsFeed({ read, emit, settleMs = CHANGE_SETTLE_MS }) {
  let timer = null;
  let reading = false;
  let again = false;
  let last = null;
  let epoch = 0;
  let active = false;
  let stopped = false;

  const schedule = () => {
    if (stopped || !active || timer) return;
    timer = setTimeout(flush, settleMs);
    timer.unref?.();
  };

  async function flush() {
    timer = null;
    if (stopped || !active) return;
    if (reading) {
      again = true;
      return;
    }
    const runEpoch = epoch;
    reading = true;
    try {
      const state = await read();
      if (stopped || !active || runEpoch !== epoch) return;
      const key = changeKey(state);
      if (key === last) return;
      last = key;
      emit(changedEvent(state));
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

  return {
    signal: schedule,
    setActive: (next) => {
      const on = next === true;
      if (on === active) return;
      active = on;
      epoch += 1;
      if (!active) {
        clearTimeout(timer);
        timer = null;
        again = false;
        last = null;
      }
    },
    stop: () => {
      stopped = true;
      active = false;
      epoch += 1;
      clearTimeout(timer);
      timer = null;
      again = false;
    },
  };
}
