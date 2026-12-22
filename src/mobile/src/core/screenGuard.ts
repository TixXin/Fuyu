export type ScreenGuardState = "ready" | "waiting" | "failed";

const RETRY_MS = 1000;

export function createScreenGuard(apply: (on: boolean) => Promise<void>, schedule: (run: () => void, ms: number) => () => void = later) {
  const listeners = new Set<() => void>();
  let holds = 0;
  let enabled = true;
  let applied: boolean | null = false;
  let failed = false;
  let cancelRetry: (() => void) | null = null;
  let queue: Promise<void> = Promise.resolve();

  const state = (): ScreenGuardState => (!enabled || applied === true ? "ready" : failed ? "failed" : "waiting");
  const emit = () => {
    for (const listener of listeners) listener();
  };

  async function settle() {
    const next = enabled && holds > 0;
    if (next === applied) return;
    applied = null;
    try {
      await apply(next);
      applied = next;
      failed = false;
    } catch {
      failed = next;
      if (next) cancelRetry ??= schedule(retry, RETRY_MS);
    }
    emit();
  }

  function retry() {
    cancelRetry = null;
    if (enabled && holds > 0) void sync();
  }

  function sync(): Promise<boolean> {
    queue = queue.then(settle);
    return queue.then(() => state() === "ready");
  }

  function dropRetry() {
    if (enabled && holds > 0) return;
    cancelRetry?.();
    cancelRetry = null;
    failed = false;
  }

  return {
    state,
    subscribe(listener: () => void) {
      listeners.add(listener);
      return () => {
        listeners.delete(listener);
      };
    },
    hold(): { ready: Promise<boolean>; release: () => void } {
      holds += 1;
      let held = true;
      return {
        ready: sync(),
        release() {
          if (!held) return;
          held = false;
          holds -= 1;
          dropRetry();
          void sync();
        },
      };
    },
    setEnabled(on: boolean) {
      if (enabled === on) return;
      enabled = on;
      dropRetry();
      emit();
      void sync();
    },
  };
}

function later(run: () => void, ms: number): () => void {
  const timer = setTimeout(run, ms);
  return () => clearTimeout(timer);
}
