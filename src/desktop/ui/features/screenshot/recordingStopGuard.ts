export const RECORDING_STOP_GUARD_MS = 350;

export function remainingStopGuardMs(
  shownAtMs: number | null,
  nowMs: number,
  guardMs = RECORDING_STOP_GUARD_MS,
): number {
  if (shownAtMs === null || !Number.isFinite(shownAtMs) || !Number.isFinite(nowMs) || guardMs <= 0) {
    return 0;
  }
  const elapsed = nowMs - shownAtMs;
  if (elapsed < 0) return guardMs;
  return Math.max(0, guardMs - elapsed);
}

export function isStopGuarded(
  shownAtMs: number | null,
  nowMs: number,
  guardMs = RECORDING_STOP_GUARD_MS,
): boolean {
  return remainingStopGuardMs(shownAtMs, nowMs, guardMs) > 0;
}

export function shouldStartStopGuard(wasActive: boolean, isActive: boolean): boolean {
  return !wasActive && isActive;
}
