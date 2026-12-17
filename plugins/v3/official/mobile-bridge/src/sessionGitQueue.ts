import { gitError, GIT_MAX_CONCURRENT, GIT_MAX_QUEUED } from "./sessionGitRules.ts";

export function afterMs(fn: () => void, ms: number): () => void {
  // eslint-disable-next-line fuyu/no-unmanaged-timer -- plain git helper without a plugin ctx; every caller cancels the timer when the process settles
  const handle = setTimeout(fn, ms);
  return () => clearTimeout(handle);
}

export function createGitGate(limit: number, maxQueued: number): <T>(task: () => Promise<T>) => Promise<T> {
  let active = 0;
  const waiting: (() => void)[] = [];
  return async <T>(task: () => Promise<T>): Promise<T> => {
    if (active >= limit) {
      if (waiting.length >= maxQueued) throw gitError("BUSY", "git is busy, try again shortly");
      await new Promise<void>((resolve) => waiting.push(resolve));
    } else {
      active += 1;
    }
    try {
      return await task();
    } finally {
      const next = waiting.shift();
      if (next) next();
      else active -= 1;
    }
  };
}

export const runInGitGate = createGitGate(GIT_MAX_CONCURRENT, GIT_MAX_QUEUED);
