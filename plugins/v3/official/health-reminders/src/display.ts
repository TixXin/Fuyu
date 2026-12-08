import type { HealthSettings } from "./settingsModel.ts";
import { isWaterGoalMet, type HealthState, type ReminderKind } from "./model.ts";

export function remainingForKind(state: HealthState, settings: HealthSettings, kind: ReminderKind, now: number): number | null {
  if (kind === "sedentary") {
    if (!settings.sedentary.enabled) return null;
    if (state.sedentary.dueAt !== null) return 0;
    if (state.sedentary.snoozedUntil !== null) return Math.max(0, state.sedentary.snoozedUntil - now);
    return Math.max(0, settings.sedentary.intervalMinutes * 60_000 - state.sedentary.elapsedMs);
  }
  if (kind === "water") {
    if (!settings.water.enabled) return null;
    if (settings.water.quietAfterGoal && isWaterGoalMet(state, settings)) return null;
    if (state.water.dueAt !== null) return 0;
    if (state.water.snoozedUntil !== null) return Math.max(0, state.water.snoozedUntil - now);
    return Math.max(0, settings.water.intervalMinutes * 60_000 - state.water.elapsedMs);
  }
  if (!settings.eyeCare.enabled) return null;
  if (state.eyeCare.restingUntil !== null) return Math.max(0, state.eyeCare.restingUntil - now);
  if (state.eyeCare.dueAt !== null) return 0;
  if (state.eyeCare.snoozedUntil !== null) return Math.max(0, state.eyeCare.snoozedUntil - now);
  return Math.max(0, settings.eyeCare.intervalMinutes * 60_000 - state.eyeCare.elapsedMs);
}

export function activeDueKinds(state: HealthState, settings: HealthSettings): ReminderKind[] {
  const due: ReminderKind[] = [];
  if (settings.eyeCare.enabled && state.eyeCare.dueAt !== null) due.push("eyeCare");
  if (settings.sedentary.enabled && state.sedentary.dueAt !== null) due.push("sedentary");
  if (settings.water.enabled && state.water.dueAt !== null && !(settings.water.quietAfterGoal && isWaterGoalMet(state, settings))) {
    due.push("water");
  }
  return due;
}

export function nextUpcoming(state: HealthState, settings: HealthSettings, now: number): { kind: ReminderKind; remainingMs: number } | null {
  const kinds: ReminderKind[] = ["eyeCare", "sedentary", "water"];
  let best: { kind: ReminderKind; remainingMs: number } | null = null;
  for (const kind of kinds) {
    const left = remainingForKind(state, settings, kind, now);
    if (left === null) continue;
    if (!best || left < best.remainingMs) best = { kind, remainingMs: left };
  }
  return best;
}

export function formatCountdown(ms: number): string {
  const totalSec = Math.max(0, Math.ceil(ms / 1000));
  const minutes = Math.floor(totalSec / 60);
  const seconds = totalSec % 60;
  if (minutes >= 60) {
    const hours = Math.floor(minutes / 60);
    const remMin = minutes % 60;
    return `${hours}h ${String(remMin).padStart(2, "0")}m`;
  }
  return `${String(minutes).padStart(2, "0")}:${String(seconds).padStart(2, "0")}`;
}
