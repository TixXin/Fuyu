import { parseClockMinutes, type OffWorkSettings } from "./model.ts";
import type { OffWorkEvaluation } from "./schedule.ts";

export const BUBBLE_MS = 3 * 60_000;

export function offWorkAt(at: number, workEnd: string): number | null {
  const minutes = parseClockMinutes(workEnd);
  if (minutes === null) return null;
  const day = new Date(at);
  return new Date(day.getFullYear(), day.getMonth(), day.getDate(), Math.floor(minutes / 60), minutes % 60).getTime();
}

export function bubbleDue(
  view: Pick<OffWorkEvaluation, "phase" | "todayWorkday">,
  settings: Pick<OffWorkSettings, "offWorkBubble" | "workEnd">,
  at: number,
): boolean {
  if (!settings.offWorkBubble || !view.todayWorkday || view.phase !== "after-work") return false;
  const end = offWorkAt(at, settings.workEnd);
  return end !== null && at >= end && at < end + BUBBLE_MS;
}
