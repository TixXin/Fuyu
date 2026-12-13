import { invoke } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";
import type { PomodoroRound } from "./pomodoroRound";

export const POMODORO_FINISHED_EVENT = "pomodoro-finished";

export function reportPomodoro(round: PomodoroRound | null): Promise<void> {
  return invoke<void>("report_pomodoro", { round });
}

export function getFinishedPomodoros(): Promise<PomodoroRound[] | null> {
  return invoke<PomodoroRound[] | null>("get_finished_pomodoros");
}

export function forgetFinishedPomodoros(endsAt: readonly number[]): Promise<void> {
  return invoke<void>("forget_finished_pomodoros", { endsAt });
}

export function dismissPomodoroReminder(endsAt: number): Promise<boolean> {
  return invoke<boolean>("act_on_island_reminder", { id: `pomodoro:${endsAt}`, action: "dismiss" });
}

export function listenPomodoroFinished(handler: (round: PomodoroRound & { announce: boolean }) => void): Promise<UnlistenFn> {
  return listen<PomodoroRound & { announce: boolean }>(POMODORO_FINISHED_EVENT, ({ payload }) => handler(payload));
}
