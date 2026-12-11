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

export const WHEEL_COMMIT_MS = 260;

const WHEEL_NOTCH = 120;
const WHEEL_LINE_PX = 40;
const WHEEL_PAGE_PX = 800;
const WHEEL_PX_MS = WHEEL_SEEK_STEP_MS / 100;
const WHEEL_EVENT_MAX_MS = WHEEL_SEEK_STEP_MS * 3;

export type WheelInput = {
  deltaX: number;
  deltaY: number;
  deltaMode?: number;
  wheelDeltaX?: number;
  wheelDeltaY?: number;
};

export function wheelSeekDeltaMs(input: WheelInput, reverse = false): number | null {
  const vertical = Math.abs(input.deltaY) >= Math.abs(input.deltaX);
  const delta = vertical ? -input.deltaY : input.deltaX;
  if (!Number.isFinite(delta) || delta === 0) return null;
  const legacy = Math.abs((vertical ? input.wheelDeltaY : input.wheelDeltaX) ?? 0);
  const distance = Math.abs(delta);
  const ms = input.deltaMode === 1
    ? distance * WHEEL_LINE_PX * WHEEL_PX_MS
    : input.deltaMode === 2
      ? distance * WHEEL_PAGE_PX * WHEEL_PX_MS
      : legacy >= WHEEL_NOTCH && legacy % WHEEL_NOTCH === 0
        ? (legacy / WHEEL_NOTCH) * WHEEL_SEEK_STEP_MS
        : distance * WHEEL_PX_MS;
  const sign = (delta > 0) !== reverse ? 1 : -1;
  return sign * Math.min(WHEEL_EVENT_MAX_MS, Math.round(ms));
}

export function seekMsFromWheel(currentMs: number, durationMs: number, input: WheelInput, reverse = false): number | null {
  if (!Number.isFinite(durationMs) || durationMs <= 0) return null;
  const delta = wheelSeekDeltaMs(input, reverse);
  if (delta === null) return null;
  return clampSeekMs(currentMs + delta, durationMs);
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
