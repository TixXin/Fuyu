import { DIAGNOSTIC_ACK_STORAGE_KEY, parseAckTimestamp } from "./diagnostics.ts";

export function loadCrashNoticeAckAt(): number | null {
  try {
    return parseAckTimestamp(window.localStorage.getItem(DIAGNOSTIC_ACK_STORAGE_KEY));
  } catch {
    return null;
  }
}

export function saveCrashNoticeAckAt(atMs: number): void {
  if (!Number.isFinite(atMs) || atMs <= 0) return;
  try {
    window.localStorage.setItem(DIAGNOSTIC_ACK_STORAGE_KEY, String(Math.floor(atMs)));
  } catch {
    return;
  }
}
