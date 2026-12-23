import type { SubmitOutcome } from "./policy.ts";

export const ANSWER_WITHIN_MS = 138_000;
export const MIN_ON_ISLAND_MS = 20_000;
export const MAX_OPEN = 4;
export const RETRY_MS = 1_000;

export type AskResult = { kind: "answered"; outcome: SubmitOutcome } | { kind: "unasked" } | { kind: "late" };

export interface AskerDeps<T> {
  submit(request: T): Promise<SubmitOutcome>;
  later(run: () => void, ms: number): () => unknown;
  now(): number;
}

interface Waiting {
  session: string;
  start(): void;
}

function isRateLimited(error: unknown): boolean {
  const { code, data } = (error ?? {}) as { code?: unknown; data?: { reason?: unknown } };
  return code === "rate-limited" || data?.reason === "rate-limited";
}

export function createAsker<T extends { sessionId: string }>({ submit, later, now }: AskerDeps<T>) {
  const open = new Set<string>();
  let waiting: Waiting[] = [];

  const startNext = () => {
    for (const item of [...waiting]) {
      if (open.size >= MAX_OPEN) return;
      if (open.has(item.session)) continue;
      waiting = waiting.filter((other) => other !== item);
      open.add(item.session);
      item.start();
    }
  };

  return (request: T, until: number): Promise<AskResult> =>
    new Promise((resolve, reject) => {
      let asked = false;
      let over = false;
      let stopTimer: () => unknown = () => {};
      const finish = (settle: () => void) => {
        if (over) return;
        over = true;
        void stopTimer();
        settle();
      };
      const release = () => {
        open.delete(request.sessionId);
        startNext();
      };
      const attempt = () => {
        if (over) return release();
        asked = true;
        submit(request).then(
          (outcome) => {
            finish(() => resolve(outcome.reason === "timeout" ? { kind: "late" } : { kind: "answered", outcome }));
            release();
          },
          (error: unknown) => {
            if (isRateLimited(error)) {
              asked = false;
              later(attempt, RETRY_MS);
              return;
            }
            finish(() => reject(error));
            release();
          },
        );
      };
      const item: Waiting = { session: request.sessionId, start: attempt };
      const lastCall = () => {
        if (asked) {
          stopTimer = later(() => finish(() => resolve({ kind: "late" })), MIN_ON_ISLAND_MS);
          return;
        }
        waiting = waiting.filter((other) => other !== item);
        finish(() => resolve({ kind: "unasked" }));
      };
      stopTimer = later(lastCall, Math.max(0, until - MIN_ON_ISLAND_MS - now()));
      waiting.push(item);
      startNext();
    });
}
