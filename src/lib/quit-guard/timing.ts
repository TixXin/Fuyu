export const APP_QUIT_CONFIRM_EVENT = "app-quit-confirm";
export const DEFAULT_QUIT_CONFIRM_MS = 1500;
const MIN_QUIT_CONFIRM_MS = 300;
const MAX_QUIT_CONFIRM_MS = 5000;

export function clampQuitConfirmDuration(value: unknown): number {
  if (typeof value !== "number" || !Number.isFinite(value)) return DEFAULT_QUIT_CONFIRM_MS;
  return Math.max(MIN_QUIT_CONFIRM_MS, Math.min(MAX_QUIT_CONFIRM_MS, Math.round(value)));
}
