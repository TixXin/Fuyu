import type { HealthSettings } from "./settingsModel.ts";
import { isWaterGoalMet, pauseReasonOf, type HealthState, type ReminderKind } from "./model.ts";

function liveElapsedMs(slotElapsedMs: number, state: HealthState, settings: HealthSettings, now: number): number {
  if (pauseReasonOf(state, settings) !== null) return slotElapsedMs;
  const extra = state.lastTickAt > 0 && now > state.lastTickAt ? now - state.lastTickAt : 0;
  return slotElapsedMs + extra;
}

export function remainingForKind(state: HealthState, settings: HealthSettings, kind: ReminderKind, now: number): number | null {
  if (kind === "sedentary") {
    if (!settings.sedentary.enabled) return null;
    if (state.sedentary.dueAt !== null) return 0;
    if (state.sedentary.snoozedUntil !== null) return Math.max(0, state.sedentary.snoozedUntil - now);
    return Math.max(0, settings.sedentary.intervalMinutes * 60_000 - liveElapsedMs(state.sedentary.elapsedMs, state, settings, now));
  }
  if (kind === "water") {
    if (!settings.water.enabled) return null;
    if (settings.water.quietAfterGoal && isWaterGoalMet(state, settings)) return null;
    if (state.water.dueAt !== null) return 0;
    if (state.water.snoozedUntil !== null) return Math.max(0, state.water.snoozedUntil - now);
    return Math.max(0, settings.water.intervalMinutes * 60_000 - liveElapsedMs(state.water.elapsedMs, state, settings, now));
  }
  if (!settings.eyeCare.enabled) return null;
  if (state.eyeCare.restingUntil !== null) return Math.max(0, state.eyeCare.restingUntil - now);
  if (state.eyeCare.dueAt !== null) return 0;
  if (state.eyeCare.snoozedUntil !== null) return Math.max(0, state.eyeCare.snoozedUntil - now);
  return Math.max(0, settings.eyeCare.intervalMinutes * 60_000 - liveElapsedMs(state.eyeCare.elapsedMs, state, settings, now));
}

export function shouldTickPageCountdown(state: HealthState, settings: HealthSettings, now: number): boolean {
  if (!settings.sedentary.enabled && !settings.water.enabled && !settings.eyeCare.enabled) return false;
  if (settings.eyeCare.enabled && state.eyeCare.restingUntil !== null && state.eyeCare.restingUntil > now) return true;
  if (pauseReasonOf(state, settings) !== null) return false;
  if (settings.sedentary.enabled && state.sedentary.dueAt === null) return true;
  if (settings.eyeCare.enabled && state.eyeCare.dueAt === null) return true;
  return false;
}

export function shouldTickBarCountdown(state: HealthState, settings: HealthSettings, now: number): boolean {
  if (!settings.showInBar) return false;
  const pauseReason = pauseReasonOf(state, settings);
  if (pauseReason === "quiet") return false;
  if (activeDueKinds(state, settings).length > 0) return false;
  if (settings.barMetric === "water" && settings.water.enabled) return false;
  if (settings.eyeCare.enabled && state.eyeCare.restingUntil !== null && state.eyeCare.restingUntil > now && settings.barMetric !== "sedentary") {
    return true;
  }
  if (pauseReason !== null) return false;
  if (settings.barMetric === "sedentary") return settings.sedentary.enabled && state.sedentary.dueAt === null;
  return nextUpcoming(state, settings, now) !== null;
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
