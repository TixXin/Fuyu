import type { Context } from "@fuyu/plugin-base";
import {
  fuyuPomodoroV1,
  type FuyuPomodoroRunState,
  type FuyuPomodoroStatusResult,
  type FuyuPomodoroTodayResult,
} from "@fuyu/plugin-services";
import { isPaused, isTicking, remainingMs, todayKey, type PomodoroSnapshot } from "./model.ts";

function runStateOf(snapshot: PomodoroSnapshot): FuyuPomodoroRunState {
  const timer = snapshot.timer;
  if (!timer || !snapshot.phase) return "idle";
  if (timer.alerted) return "ringing";
  if (isTicking(timer, snapshot.at)) return "running";
  if (isPaused(timer, snapshot.at)) return "paused";
  return "idle";
}

export function buildPomodoroStatus(snapshot: PomodoroSnapshot): FuyuPomodoroStatusResult {
  const state = runStateOf(snapshot);
  const active = state !== "idle";
  const left = active && snapshot.timer ? remainingMs(snapshot.timer, snapshot.at) : null;
  const endsAt = state === "running" && left !== null ? snapshot.at + left : null;
  return {
    active,
    state,
    phase: active ? snapshot.phase : null,
    remainingMs: left,
    plannedMs: active ? snapshot.plannedMs : null,
    endsAt,
    activeTodoId: active ? snapshot.activeTodoId : null,
    activeLabel: active ? snapshot.activeLabel : "",
    breakDue: snapshot.breakDue,
    awayPaused: active ? snapshot.awayPaused : null,
    rounds: snapshot.rounds,
    dailyGoal: snapshot.settings.dailyGoal,
    at: snapshot.at,
  };
}

export function buildPomodoroToday(snapshot: PomodoroSnapshot, date = todayKey(new Date(snapshot.at))): FuyuPomodoroTodayResult {
  return {
    date,
    rounds: snapshot.rounds,
    dailyGoal: snapshot.settings.dailyGoal,
    focusMinutes: snapshot.settings.focusMinutes,
    shortBreakMinutes: snapshot.settings.shortBreakMinutes,
    longBreakMinutes: snapshot.settings.longBreakMinutes,
    roundsBeforeLong: snapshot.settings.roundsBeforeLong,
    at: snapshot.at,
  };
}

export function registerPomodoroService(
  ctx: Context,
  getSnapshot: () => PomodoroSnapshot,
): { notifyChanged: (snapshot: PomodoroSnapshot) => void } {
  const services = (ctx as unknown as { services?: { provide?: Context["services"]["provide"] } }).services;
  if (typeof services?.provide !== "function") {
    return { notifyChanged: () => {} };
  }
  const provider = services.provide(fuyuPomodoroV1, {
    status: () => buildPomodoroStatus(getSnapshot()),
    today: () => buildPomodoroToday(getSnapshot()),
  });
  return {
    notifyChanged(snapshot) {
      try {
        provider.emit("changed", buildPomodoroStatus(snapshot));
      } catch {
        return;
      }
    },
  };
}
