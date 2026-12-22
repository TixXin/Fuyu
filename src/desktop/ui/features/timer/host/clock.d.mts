import type { Timer } from "../timers.ts";

export const CLOCK_SLACK_MS: number;
export function createTimerClock(clocks?: { wall?: () => number; steady?: () => number }): {
  settle(timers: readonly Timer[]): { now: number; timers: readonly Timer[] };
};
