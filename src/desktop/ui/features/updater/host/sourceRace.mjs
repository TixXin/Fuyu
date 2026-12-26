export const SILENT_MS = 2000;
export const MAX_RACING = 3;
export const CLAIM_BYTES = 64 * 1024;
export const WATCH_MS = 15000;
export const SLOW_BYTES = 100 * 1024;
export const PATIENT_MS = 6000;
export const PAUSED_MS = 5000;

const isDirect = (lane) => !lane.source.prefix;
const perSecond = (bytes, elapsedMs) => (bytes * 1000) / Math.max(elapsedMs, 1);

export function raceSources(sources, attempt, { hedge = true, silentMs = SILENT_MS, maxRacing = MAX_RACING, watchMs = WATCH_MS, slowBytes = SLOW_BYTES, patientMs = PATIENT_MS, now = () => Date.now() } = {}) {
  return new Promise((resolve) => {
    const queue = sources.map((source, index) => ({ source, index, again: false }));
    const running = new Set();
    const failures = [];
    const slow = [];
    let settled = false;
    let holder = null;
    let held = null;
    let timer = null;
    let over = false;

    const end = (result) => {
      over = true;
      clearTimeout(timer);
      const lively = [...running].some((lane) => isDirect(lane) && lane.movedAt !== null && now() - lane.movedAt < silentMs);
      for (const lane of running) lane.controller.abort();
      running.clear();
      failures.sort((a, b) => a.index - b.index);
      resolve({ ...result, directLively: lively, failures });
    };

    const watch = () => {
      clearTimeout(timer);
      if (over || !hedge) return;
      if (holder) {
        if (!settled) timer = setTimeout(measure, watchMs);
        return;
      }
      if (queue.length === 0 && slow.length === 0) return;
      timer = setTimeout(() => {
        launch(true);
        watch();
      }, slow.length === 0 || settled ? silentMs : patientMs);
    };

    const measure = () => {
      const lane = holder;
      const speed = perSecond(lane.watched, lane.movedAt - lane.watchedFrom);
      lane.watchedFrom = now();
      lane.watched = 0;
      if (speed < slowBytes && now() - lane.movedAt < PAUSED_MS) {
        if (queue.length === 0) settled = true;
        if (!settled || slow.some((other) => other.speed > speed)) {
          giveUp(lane, speed);
          return;
        }
      }
      watch();
    };

    const giveUp = (lane, speed) => {
      running.delete(lane);
      holder = null;
      lane.controller.abort();
      slow.push({ speed, source: lane.source, index: lane.index });
      const direct = queue.findIndex(isDirect);
      if (direct > 0) queue.unshift(...queue.splice(direct, 1));
      launch();
    };

    const bringBackSlow = () => {
      settled = true;
      slow.sort((a, b) => b.speed - a.speed);
      queue.push(...slow.splice(0).map(({ source, index }) => ({ source, index, again: false })));
    };

    const launch = (waited = false) => {
      if (over || holder || running.size >= maxRacing) return;
      if (queue.length === 0 && slow.length > 0 && (waited || running.size === 0)) bringBackSlow();
      if (queue.length === 0) return;
      const lane = { ...queue.shift(), controller: new AbortController(), movedAt: null, begunAt: null, received: 0, watchedFrom: 0, watched: 0, missing: false };
      running.add(lane);
      const handle = {
        signal: lane.controller.signal,
        moved: () => {
          if (!running.has(lane)) return;
          lane.movedAt = now();
          lane.begunAt ??= lane.movedAt;
          if (!holder) watch();
        },
        received: (bytes) => {
          if (!running.has(lane)) return;
          lane.movedAt = now();
          if (holder === lane) {
            lane.watched += bytes;
            return;
          }
          lane.begunAt ??= lane.movedAt;
          lane.received += bytes;
          const waited = lane.movedAt - lane.begunAt;
          if (waited < silentMs || perSecond(lane.received, waited) >= slowBytes) watch();
        },
        missing: () => {
          lane.missing = true;
        },
        claim: () => claim(lane),
        holding: () => holder === lane,
      };
      Promise.resolve()
        .then(() => attempt(lane.source, handle))
        .then((value) => succeeded(lane, value), (error) => failed(lane, error));
      watch();
    };

    const claim = (lane) => {
      if (!running.has(lane)) return false;
      if (holder === lane) return true;
      holder = lane;
      lane.watchedFrom = now();
      for (const other of [...running]) {
        if (other === lane) continue;
        running.delete(other);
        other.controller.abort();
        if (!other.again || isDirect(other)) queue.push({ source: other.source, index: other.index, again: true });
      }
      watch();
      return true;
    };

    const succeeded = (lane, value) => {
      if (!running.delete(lane)) return;
      if (lane.missing && !isDirect(lane) && [...running].some(isDirect)) {
        held ??= { value, source: lane.source };
        launch();
        return;
      }
      end({ ok: true, value, source: lane.source });
    };

    const failed = (lane, error) => {
      if (!running.delete(lane)) return;
      lane.controller.abort();
      if (holder === lane) holder = null;
      failures.push({ index: lane.index, source: lane.source.name, error });
      if (held && isDirect(lane)) {
        end({ ok: true, ...held });
        return;
      }
      launch();
      if (running.size === 0) end({ ok: false });
      else watch();
    };

    launch();
    if (running.size === 0) end({ ok: false });
  });
}
