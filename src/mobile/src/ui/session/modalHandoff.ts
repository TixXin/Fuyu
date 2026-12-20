export type ModalHandoff<T> = {
  queue: (value: T) => void;
  onDismiss: () => void;
  cancel: () => void;
};

export const IOS_DISMISS_FALLBACK_MS = 420;
export const ANDROID_DISMISS_DELAY_MS = 80;

export function createModalHandoff<T>(options: {
  platform: string;
  onRun: (value: T) => void;
  setTimer?: (fn: () => void, ms: number) => ReturnType<typeof setTimeout>;
  clearTimer?: (id: ReturnType<typeof setTimeout>) => void;
}): ModalHandoff<T> {
  const schedule = options.setTimer ?? setTimeout;
  const unschedule = options.clearTimer ?? clearTimeout;
  let pending: T | null = null;
  let timer: ReturnType<typeof setTimeout> | null = null;

  const clear = () => {
    if (timer !== null) {
      unschedule(timer);
      timer = null;
    }
  };

  const flush = () => {
    clear();
    if (pending === null) return;
    const value = pending;
    pending = null;
    options.onRun(value);
  };

  return {
    queue(value: T) {
      clear();
      pending = value;
      const delay = options.platform === "ios" ? IOS_DISMISS_FALLBACK_MS : ANDROID_DISMISS_DELAY_MS;
      timer = schedule(flush, delay);
    },
    onDismiss() {
      flush();
    },
    cancel() {
      clear();
      pending = null;
    },
  };
}
