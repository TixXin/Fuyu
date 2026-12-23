export const SILENT_MS = 2000;
export const MAX_RACING = 3;
export const CLAIM_BYTES = 64 * 1024;

const isDirect = (lane) => !lane.source.prefix;

export function raceSources(sources, attempt, { hedge = true, silentMs = SILENT_MS, maxRacing = MAX_RACING, now = () => Date.now() } = {}) {
  return new Promise((resolve) => {
    const queue = sources.map((source, index) => ({ source, index, again: false }));
    const running = new Set();
    const failures = [];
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
      if (over || !hedge || holder || queue.length === 0) return;
      timer = setTimeout(() => {
        launch();
        watch();
      }, silentMs);
    };

    const launch = () => {
      if (over || holder || running.size >= maxRacing || queue.length === 0) return;
      const lane = { ...queue.shift(), controller: new AbortController(), movedAt: null, missing: false };
      running.add(lane);
      const handle = {
        signal: lane.controller.signal,
        moved: () => {
          if (!running.has(lane)) return;
          lane.movedAt = now();
          watch();
        },
        missing: () => {
          lane.missing = true;
        },
        claim: () => claim(lane),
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
      clearTimeout(timer);
      for (const other of [...running]) {
        if (other === lane) continue;
        running.delete(other);
        other.controller.abort();
        if (!other.again || isDirect(other)) queue.push({ source: other.source, index: other.index, again: true });
      }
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
