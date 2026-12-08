export const CLICK_EXPAND_WINDOW_MS = 1000;
export const CLICK_FOCUS_RETRY_MS = 120;
export const CLICK_FOCUS_MAX_TRIES = 10;

export function expandedByClick(pressedAt: number | null, now: number): boolean {
  return pressedAt !== null && now >= pressedAt && now - pressedAt <= CLICK_EXPAND_WINDOW_MS;
}

export type ClickFocusRetryOptions = {
  maxTries?: number;
  retryMs?: number;
  schedule?: (run: () => void, ms: number) => ReturnType<typeof setTimeout>;
  cancel?: (timer: ReturnType<typeof setTimeout>) => void;
  onError?: (error: unknown) => void;
};

export function retryClickFocus(
  takeFocus: () => Promise<boolean>,
  options: ClickFocusRetryOptions = {},
): () => void {
  const maxTries = options.maxTries ?? CLICK_FOCUS_MAX_TRIES;
  const retryMs = options.retryMs ?? CLICK_FOCUS_RETRY_MS;
  const schedule = options.schedule ?? ((run, ms) => setTimeout(run, ms));
  const cancel = options.cancel ?? ((timer) => clearTimeout(timer));
  const onError = options.onError;
  let cancelled = false;
  let timer: ReturnType<typeof setTimeout> | undefined;
  const run = (triesLeft: number) => {
    void takeFocus()
      .catch((error: unknown) => {
        onError?.(error);
        return true;
      })
      .then((settled) => {
        if (settled || cancelled || triesLeft <= 1) return;
        timer = schedule(() => run(triesLeft - 1), retryMs);
      });
  };
  run(maxTries);
  return () => {
    cancelled = true;
    if (timer !== undefined) cancel(timer);
  };
}

export type ExternalPageFocusOptions<P> = ClickFocusRetryOptions & {
  showIfHidden: () => Promise<void>;
  openPage: (page: P) => void;
  takeFocus: () => Promise<boolean>;
  onShowError?: (error: unknown) => void;
};

export function openIslandPageWithFocus<P>(page: P, options: ExternalPageFocusOptions<P>): () => void {
  let cancelled = false;
  let cancelRetry: (() => void) | null = null;
  options.openPage(page);
  void options
    .showIfHidden()
    .catch((error: unknown) => {
      options.onShowError?.(error);
    })
    .then(() => {
      if (cancelled) return;
      cancelRetry = retryClickFocus(options.takeFocus, options);
    });
  return () => {
    cancelled = true;
    cancelRetry?.();
  };
}
