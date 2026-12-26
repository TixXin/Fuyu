import type { BreakText, TimerText } from "../../i18n/sections/timer";
import { clockText, type Timer } from "./timers.ts";
import type { ShownReminder } from "./useIslandReminder";

export function reminderText({ current, more }: ShownReminder, t: Pick<BreakText, "more">): string {
  return [current.title, current.detail, more > 0 ? t.more(more) : null].filter(Boolean).join(" · ");
}

export function ringingText(ringing: readonly Timer[], t: Pick<TimerText, "timeUp" | "moreUp">): string {
  const first = ringing[0];
  if (!first) return "";
  const text = t.timeUp(clockText(first.durationMs, true));
  return ringing.length > 1 ? `${text} · ${t.moreUp(ringing.length - 1)}` : text;
}
