export const WHEEL_SEEK_STEP_MS = 5_000;
export const KEY_SEEK_STEP_MS = 5_000;

export function clampSeekMs(positionMs: number, durationMs: number): number {
  if (!Number.isFinite(durationMs) || durationMs <= 0) return 0;
  if (!Number.isFinite(positionMs)) return 0;
  return Math.max(0, Math.min(Math.round(durationMs), Math.round(positionMs)));
}

export function seekMsFromRatio(ratio: number, durationMs: number): number {
  if (!Number.isFinite(ratio) || !Number.isFinite(durationMs) || durationMs <= 0) return 0;
  const clamped = Math.max(0, Math.min(1, ratio));
  return clampSeekMs(clamped * durationMs, durationMs);
}

export function seekMsFromWheel(
  currentMs: number,
  durationMs: number,
  deltaY: number,
  deltaX = 0,
  stepMs = WHEEL_SEEK_STEP_MS,
): number | null {
  if (!Number.isFinite(durationMs) || durationMs <= 0 || !Number.isFinite(stepMs) || stepMs <= 0) return null;
  const primary = Math.abs(deltaY) >= Math.abs(deltaX) ? -deltaY : deltaX;
  if (!Number.isFinite(primary) || primary === 0) return null;
  const direction = primary > 0 ? 1 : -1;
  return clampSeekMs(currentMs + direction * stepMs, durationMs);
}

export function seekMsFromKey(
  currentMs: number,
  durationMs: number,
  key: string,
  stepMs = KEY_SEEK_STEP_MS,
): number | null {
  if (!Number.isFinite(durationMs) || durationMs <= 0) return null;
  if (key === "ArrowRight" || key === "ArrowUp") return clampSeekMs(currentMs + stepMs, durationMs);
  if (key === "ArrowLeft" || key === "ArrowDown") return clampSeekMs(currentMs - stepMs, durationMs);
  if (key === "Home") return 0;
  if (key === "End") return clampSeekMs(durationMs, durationMs);
  return null;
}
