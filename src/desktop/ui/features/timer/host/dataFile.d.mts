import type { Timer } from "../timers.ts";

export const DATA_FILE: "timers.json";
export const DATA_FORMAT: 1;
export type LoadedTimers = { timers: Timer[]; restored: boolean; kept: string | null; problem: Error | null };
export function openTimersFile(file: URL, now?: () => number): { load(): LoadedTimers; save(timers: readonly Timer[]): void };
