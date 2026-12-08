export const BLUR_WATCH_MS = 250;

export type BlurCollapseWatchDeps = {
  isForeground: () => Promise<boolean>;
  isHeld: () => boolean;
  isFocusPending: () => boolean;
  listenFocus: (handler: (focused: boolean) => void) => Promise<() => void>;
  onCollapse: () => void;
  onListenError?: (error: unknown) => void;
  setTimer?: (callback: () => void, ms: number) => ReturnType<typeof globalThis.setTimeout>;
  clearTimer?: (id: ReturnType<typeof globalThis.setTimeout>) => void;
};

export function watchCollapseOnBlur(deps: BlurCollapseWatchDeps): () => void {
  const {
    isForeground,
    isHeld,
    isFocusPending,
    listenFocus,
    onCollapse,
    onListenError,
    setTimer = (callback, ms) => globalThis.setTimeout(callback, ms),
    clearTimer = (id) => globalThis.clearTimeout(id),
  } = deps;
  let cancelled = false;
  let timer: ReturnType<typeof globalThis.setTimeout> | undefined;
  let unlisten: (() => void) | undefined;
  let generation = 0;

  const stopTimer = () => {
    if (timer !== undefined) {
      clearTimer(timer);
      timer = undefined;
    }
  };

  const check = (asked: number) => {
    void isForeground()
      .catch(() => false)
      .then((inFront) => {
        if (cancelled || asked !== generation) return;
        if (inFront || isHeld() || isFocusPending()) {
          timer = setTimer(() => check(asked), BLUR_WATCH_MS);
        } else {
          onCollapse();
        }
      });
  };

  void listenFocus((focused) => {
    generation += 1;
    stopTimer();
    if (!focused) check(generation);
  })
    .then((stop) => {
      if (cancelled) stop();
      else unlisten = stop;
    })
    .catch((error: unknown) => {
      if (onListenError) onListenError(error);
      else console.error("Failed to listen for island focus changes", error);
    });

  return () => {
    cancelled = true;
    stopTimer();
    unlisten?.();
  };
}
