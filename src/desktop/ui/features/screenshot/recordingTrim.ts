export const MIN_TRIM_SECONDS = 0.2;
export const FULL_RANGE_EPSILON = 0.05;

export type TrimRange = {
  startSec: number;
  endSec: number;
};

export function normalizeTrimRange(startSec: number, endSec: number, durationSec: number): TrimRange {
  if (!Number.isFinite(durationSec) || durationSec <= 0) {
    return { startSec: 0, endSec: 0 };
  }
  const minSpan = Math.min(MIN_TRIM_SECONDS, durationSec);
  const safeStart = Number.isFinite(startSec) ? Math.min(Math.max(0, startSec), Math.max(0, durationSec - minSpan)) : 0;
  const safeEnd = Number.isFinite(endSec) ? Math.min(Math.max(safeStart + minSpan, endSec), durationSec) : durationSec;
  return {
    startSec: Math.round(safeStart * 100) / 100,
    endSec: Math.round(safeEnd * 100) / 100,
  };
}

export function isFullTrimRange(startSec: number, endSec: number, durationSec: number): boolean {
  if (!Number.isFinite(durationSec) || durationSec <= 0) return true;
  return startSec <= FULL_RANGE_EPSILON && durationSec - endSec <= FULL_RANGE_EPSILON;
}

export function formatTrimTime(seconds: number): string {
  const safe = Number.isFinite(seconds) && seconds > 0 ? seconds : 0;
  const tenths = Math.round(safe * 10);
  const totalSeconds = Math.floor(tenths / 10);
  const frac = tenths % 10;
  const mins = Math.floor(totalSeconds / 60);
  const secs = totalSeconds % 60;
  return `${String(mins).padStart(2, "0")}:${String(secs).padStart(2, "0")}.${frac}`;
}

export function isGifPath(path: string): boolean {
  return /\.gif$/i.test(path.trim());
}
