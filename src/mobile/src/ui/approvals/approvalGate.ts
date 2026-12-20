import type { ApprovalDetail } from "./approvalDetail.ts";

export const INLINE_LINES = 4;
export const CARD_LINES = 10;
export const TAP_GAP_MS = 800;
const CHAR_WIDTH_EM = 0.65;

export type Gate = "approve" | "expand" | "computer";
export type TapGuard = { key: string; since: number };

function wide(code: number): boolean {
  return (
    (code >= 0x1100 && code <= 0x115f) ||
    (code >= 0x2e80 && code <= 0xa4cf) ||
    (code >= 0xac00 && code <= 0xd7a3) ||
    (code >= 0xf900 && code <= 0xfaff) ||
    (code >= 0xfe30 && code <= 0xfe4f) ||
    (code >= 0xff00 && code <= 0xff60) ||
    (code >= 0xffe0 && code <= 0xffe6) ||
    code >= 0x1f000
  );
}

export function estimateLines(text: string, width: number, fontSize: number, fontScale: number): number {
  if (!(width > 0) || !(fontSize > 0)) return Infinity;
  const columns = Math.max(1, Math.floor(width / (fontSize * Math.max(1, fontScale) * CHAR_WIDTH_EM)));
  let total = 0;
  for (const line of text.split("\n")) {
    let units = 0;
    for (const char of line) units += char === "\t" ? 8 : wide(char.codePointAt(0) ?? 0) ? 2 : 1;
    total += Math.max(1, Math.ceil(units / columns));
  }
  return total;
}

export function fits(limit: number, measured: number | null, estimated: number): boolean {
  return measured !== null && measured <= limit && estimated <= limit;
}

export function hiddenLines(limit: number, measured: number | null, estimated: number, text: string): number {
  const known = Math.max(measured ?? 0, Number.isFinite(estimated) ? estimated : text.split("\n").length);
  return Math.max(0, known - limit);
}

export function approvalGate(detail: ApprovalDetail, view: { expanded: boolean; fit: boolean; inline?: boolean }): Gate {
  if (detail.truncated) return "computer";
  if (view.inline && detail.fields.some((field) => field.risky)) return "expand";
  if (view.expanded) return "approve";
  return detail.invisible || !view.fit ? "expand" : "approve";
}

export function followKey(previous: TapGuard | null, key: string, now: number): TapGuard {
  return previous && previous.key === key && previous.since <= now + TAP_GAP_MS ? previous : { key, since: now };
}

export function tapWait(guard: TapGuard, key: string, now: number, lastTap: number, shiftedAt = 0): number {
  if (guard.key !== key) return TAP_GAP_MS;
  const left = (from: number) => Math.min(TAP_GAP_MS, from + TAP_GAP_MS - now);
  return Math.max(0, left(guard.since), left(lastTap), shiftedAt > 0 ? left(shiftedAt) : 0);
}

export function canTap(guard: TapGuard, key: string, now: number, lastTap: number, busy: boolean, shiftedAt = 0): boolean {
  return !busy && tapWait(guard, key, now, lastTap, shiftedAt) === 0;
}

export function placeMoved(previous: number | null, next: number): boolean {
  return previous !== null && Math.abs(previous - next) >= 1;
}

export function noteShift(current: number, now: number): number {
  return current > now + TAP_GAP_MS ? now : Math.max(current, now);
}

export function approvalTapKey(identity: string, expanded: boolean, text: string): string {
  return `${identity}\u0000${expanded ? "open" : "shut"}\u0000${text}`;
}
