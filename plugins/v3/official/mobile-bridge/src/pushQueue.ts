export type Schedule = (fn: () => void, ms: number) => () => unknown;

export interface WakeOutcome {
  ok: boolean;
  status: number;
  code?: string;
  retryable?: boolean;
  retryAfter?: number | null;
}

export interface PushJob {
  deviceId: string;
  deadline: number;
  send(): Promise<WakeOutcome>;
}

export const RETRY_DELAYS_MS = [2000, 10_000];
export const MAX_WAITING = 32;
const MAX_RETRY_AFTER_MS = 60_000;

export function isGone(outcome: WakeOutcome): boolean {
  return outcome.status === 410 || (outcome.status === 401 && (outcome.code === "BAD_SIGNATURE" || (outcome.code ?? "").startsWith("GRANT_")));
}

export function createPushQueue({ schedule, now, onGone }: { schedule: Schedule; now: () => number; onGone(deviceId: string): void }) {
  const waiting: { cancel: () => unknown }[] = [];
  let stopped = false;

  async function run(job: PushJob, attempt: number): Promise<void> {
    if (stopped || now() > job.deadline) return;
    let outcome: WakeOutcome;
    try {
      outcome = await job.send();
    } catch {
      outcome = { ok: false, status: 0, retryable: true };
    }
    if (outcome.ok || stopped) return;
    if (isGone(outcome)) {
      onGone(job.deviceId);
      return;
    }
    if (!outcome.retryable || attempt >= RETRY_DELAYS_MS.length) return;
    const delay = outcome.status === 429 && outcome.retryAfter ? Math.min(outcome.retryAfter * 1000, MAX_RETRY_AFTER_MS) : RETRY_DELAYS_MS[attempt];
    if (now() + delay > job.deadline) return;
    if (waiting.length >= MAX_WAITING) void waiting.shift()?.cancel();
    const slot = { cancel: (() => undefined) as () => unknown };
    waiting.push(slot);
    slot.cancel = schedule(() => {
      const index = waiting.indexOf(slot);
      if (index >= 0) waiting.splice(index, 1);
      void run(job, attempt + 1);
    }, delay);
  }

  return {
    add(job: PushJob): Promise<void> {
      return run(job, 0);
    },
    waiting: () => waiting.length,
    stop() {
      stopped = true;
      for (const slot of waiting.splice(0)) void slot.cancel();
    },
  };
}
