export const CLICK_EXPAND_WINDOW_MS = 1000;
export const CLICK_FOCUS_RETRY_MS = 120;
export const CLICK_FOCUS_MAX_TRIES = 10;

export function expandedByClick(pressedAt: number | null, now: number): boolean {
  return pressedAt !== null && now >= pressedAt && now - pressedAt <= CLICK_EXPAND_WINDOW_MS;
}

export type ClickFocusOptions = {
  wake?: () => Promise<unknown>;
  onError?: (error: unknown) => void;
  setTimer?: (callback: () => void, ms: number) => ReturnType<typeof globalThis.setTimeout>;
  clearTimer?: (id: ReturnType<typeof globalThis.setTimeout>) => void;
};

export function startClickFocus(
  attempt: () => Promise<boolean>,
  options: ClickFocusOptions = {},
): { promise: Promise<boolean>; cancel: () => void } {
  const {
    wake,
    onError,
    setTimer = (callback, ms) => globalThis.setTimeout(callback, ms),
    clearTimer = (id) => globalThis.clearTimeout(id),
  } = options;
  let cancelled = false;
  let timer: ReturnType<typeof globalThis.setTimeout> | undefined;
  let finishWait: (() => void) | undefined;

  const cancel = () => {
    cancelled = true;
    if (timer !== undefined) {
      clearTimer(timer);
      timer = undefined;
    }
    finishWait?.();
    finishWait = undefined;
  };

  const promise = (async () => {
    if (wake) {
      try {
        await wake();
      } catch (error) {
        onError?.(error);
        return false;
      }
    }
    for (let triesLeft = CLICK_FOCUS_MAX_TRIES; triesLeft > 0; triesLeft -= 1) {
      if (cancelled) return false;
      let settled = false;
      try {
        settled = await attempt();
      } catch (error) {
        onError?.(error);
        return false;
      }
      if (settled || cancelled) return settled && !cancelled;
      if (triesLeft > 1) {
        await new Promise<void>((resolve) => {
          finishWait = resolve;
          timer = setTimer(() => {
            timer = undefined;
            finishWait = undefined;
            resolve();
          }, CLICK_FOCUS_RETRY_MS);
        });
      }
    }
    return false;
  })();

  return { promise, cancel };
}

export type ClickFocusControllerDeps = {
  isVisible: () => Promise<boolean>;
  showReady: () => Promise<unknown>;
  takeFocus: () => Promise<boolean>;
  onError?: (error: unknown) => void;
  setTimer?: (callback: () => void, ms: number) => ReturnType<typeof globalThis.setTimeout>;
  clearTimer?: (id: ReturnType<typeof globalThis.setTimeout>) => void;
};

export function createClickFocusController(deps: ClickFocusControllerDeps) {
  let pendingCount = 0;
  let activeCancel: (() => void) | null = null;

  const wake = async () => {
    const visible = await deps.isVisible().catch(() => true);
    if (!visible) await deps.showReady();
  };

  const focus = (): Promise<boolean> => {
    activeCancel?.();
    let pending = true;
    pendingCount += 1;
    const release = () => {
      if (!pending) return;
      pending = false;
      pendingCount -= 1;
    };
    const task = startClickFocus(deps.takeFocus, {
      wake,
      onError: deps.onError,
      setTimer: deps.setTimer,
      clearTimer: deps.clearTimer,
    });
    const cancel = () => {
      release();
      task.cancel();
    };
    activeCancel = cancel;
    return task.promise.finally(() => {
      release();
      if (activeCancel === cancel) activeCancel = null;
    });
  };

  return {
    focus,
    cancel: () => activeCancel?.(),
    isPending: () => pendingCount > 0,
  };
}
