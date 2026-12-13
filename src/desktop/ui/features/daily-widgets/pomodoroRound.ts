import type { DailyData } from "./dailyFormat.ts";
import { dayKey } from "./days.ts";

export type PomodoroRound = { endsAt: number; minutes: number };

export function withCheckin(checkins: readonly string[], day: string): string[] {
  return checkins.includes(day) ? [...checkins] : [...checkins, day].sort();
}

export function withFinishedRound(state: DailyData, { endsAt, minutes }: PomodoroRound): DailyData {
  if (state.pomodoro.endsAt !== endsAt) return state;
  const day = dayKey(new Date(endsAt));
  return {
    ...state,
    focus: { ...state.focus, [day]: (state.focus[day] ?? 0) + minutes },
    checkins: withCheckin(state.checkins, day),
    pomodoro: { endsAt: null, leftMs: minutes * 60_000, minutes },
  };
}
