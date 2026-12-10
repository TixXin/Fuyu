import { parseLrc, withTranslations, type LyricLine } from "./lrc.ts";

export const LYRICS_RETRY_DELAYS_MS = [5_000, 15_000] as const;

export type RawLyricsResult = {
  lrc: string;
  translation?: string | null;
} | null;

export type LyricsLookupStatus = "idle" | "loading" | "ready" | "not-found" | "retrying" | "failed";

export type LyricsLookupState = {
  key: string | null;
  status: LyricsLookupStatus;
  lines: LyricLine[] | null;
  retryAttempt: number;
  manual: boolean;
};

export type LyricsLookupTimer = ReturnType<typeof setTimeout>;

export type LyricsLookupOptions<TQuery> = {
  lookup: (query: TQuery) => Promise<RawLyricsResult>;
  onState: (state: LyricsLookupState) => void;
  onError?: (error: unknown) => void;
  retryDelaysMs?: readonly number[];
  setTimer?: (callback: () => void, delayMs: number) => LyricsLookupTimer;
  clearTimer?: (timer: LyricsLookupTimer) => void;
};

export type LyricsLookupController<TQuery> = {
  start: (key: string, query: TQuery) => void;
  retry: () => boolean;
  cancel: () => void;
  dispose: () => void;
};

export const IDLE_LYRICS_LOOKUP_STATE: LyricsLookupState = {
  key: null,
  status: "idle",
  lines: null,
  retryAttempt: 0,
  manual: false,
};

export function parseLyricsResult(raw: RawLyricsResult): LyricLine[] {
  if (!raw) return [];
  const parsed = parseLrc(raw.lrc).filter((line, index, all) => line.text || index < all.length - 1);
  return withTranslations(parsed, raw.translation ? parseLrc(raw.translation) : []);
}

export function createLyricsLookupController<TQuery>({
  lookup,
  onState,
  onError,
  retryDelaysMs = LYRICS_RETRY_DELAYS_MS,
  setTimer = (callback, delayMs) => setTimeout(callback, delayMs),
  clearTimer = (timer) => clearTimeout(timer),
}: LyricsLookupOptions<TQuery>): LyricsLookupController<TQuery> {
  let runId = 0;
  let disposed = false;
  let pendingTimer: LyricsLookupTimer | null = null;
  let currentKey: string | null = null;
  let currentQuery: TQuery | null = null;

  const clearPendingTimer = () => {
    if (pendingTimer === null) return;
    clearTimer(pendingTimer);
    pendingTimer = null;
  };

  const runAttempt = (token: number, key: string, query: TQuery, attempt: number, manual: boolean) => {
    onState({ key, status: "loading", lines: null, retryAttempt: attempt, manual });
    let request: Promise<RawLyricsResult>;
    try {
      request = Promise.resolve(lookup(query));
    } catch (error: unknown) {
      request = Promise.reject(error);
    }
    void request.then(
      (raw) => {
        if (disposed || token !== runId) return;
        const lines = parseLyricsResult(raw);
        if (lines.length > 0) {
          onState({ key, status: "ready", lines, retryAttempt: attempt, manual });
          return;
        }
        onState({ key, status: "not-found", lines: null, retryAttempt: attempt, manual });
      },
      (error: unknown) => {
        if (disposed || token !== runId) return;
        onError?.(error);
        const delay = retryDelaysMs[attempt];
        if (delay !== undefined && delay >= 0) {
          onState({ key, status: "retrying", lines: null, retryAttempt: attempt + 1, manual });
          pendingTimer = setTimer(() => {
            pendingTimer = null;
            if (disposed || token !== runId) return;
            runAttempt(token, key, query, attempt + 1, false);
          }, delay);
          return;
        }
        onState({ key, status: "failed", lines: null, retryAttempt: attempt, manual });
      },
    );
  };

  return {
    start(key, query) {
      if (disposed) return;
      clearPendingTimer();
      runId += 1;
      currentKey = key;
      currentQuery = query;
      runAttempt(runId, key, query, 0, false);
    },
    retry() {
      if (disposed || currentKey === null || currentQuery === null) return false;
      clearPendingTimer();
      runId += 1;
      runAttempt(runId, currentKey, currentQuery, 0, true);
      return true;
    },
    cancel() {
      if (disposed) return;
      clearPendingTimer();
      runId += 1;
      currentKey = null;
      currentQuery = null;
      onState(IDLE_LYRICS_LOOKUP_STATE);
    },
    dispose() {
      disposed = true;
      clearPendingTimer();
      runId += 1;
      currentKey = null;
      currentQuery = null;
    },
  };
}
