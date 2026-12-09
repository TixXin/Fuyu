import type { ServiceDefinition } from "../define.mjs";

export type FuyuPomodoroPhase = "focus" | "short" | "long";
export type FuyuPomodoroBreakKind = "short" | "long";
export type FuyuPomodoroAwayReason = "lock" | "sleep";
export type FuyuPomodoroRunState = "idle" | "running" | "paused" | "ringing";

export type FuyuPomodoroStatusResult = {
  active: boolean;
  state: FuyuPomodoroRunState;
  phase: FuyuPomodoroPhase | null;
  remainingMs: number | null;
  plannedMs: number | null;
  endsAt: number | null;
  activeTodoId: string | null;
  activeLabel: string;
  breakDue: FuyuPomodoroBreakKind | null;
  awayPaused: FuyuPomodoroAwayReason | null;
  rounds: number;
  dailyGoal: number;
  at: number;
};

export type FuyuPomodoroTodayResult = {
  date: string;
  rounds: number;
  dailyGoal: number;
  focusMinutes: number;
  shortBreakMinutes: number;
  longBreakMinutes: number;
  roundsBeforeLong: number;
  at: number;
};

export type FuyuPomodoroMethods = {
  /** Returns the current pomodoro phase, timer state, active task label and today's round count from @fuyu/pomodoro. */
  status(): FuyuPomodoroStatusResult;
  /** Returns today's completed rounds, daily goal and timing settings from @fuyu/pomodoro. */
  today(): FuyuPomodoroTodayResult;
};

export type FuyuPomodoroEvents = {
  /** Fired whenever the pomodoro phase, run state, active task or daily rounds change (not every second tick). */
  changed: FuyuPomodoroStatusResult;
};

/** @since 0.3.17-beta.3 */
export declare const fuyuPomodoroV1: ServiceDefinition<FuyuPomodoroMethods, FuyuPomodoroEvents, Record<never, never>>;
