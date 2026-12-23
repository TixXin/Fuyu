import { dateKeyOf, effectiveDate, parseLocalDate, yearsSince } from "./days.ts";
import type { CountdownItem, CountdownSettings, Reminded } from "./model.ts";
import { addDays } from "./repeat.ts";

export const REMIND_HOUR = 9;

export type DueReminder = { item: CountdownItem; type: "day" | "ahead"; days: number; date: string; years: number };

export function dueReminders(
  items: readonly CountdownItem[],
  settings: CountdownSettings,
  reminded: Reminded,
  at: number,
): DueReminder[] {
  if (new Date(at).getHours() < REMIND_HOUR) return [];
  const today = dateKeyOf(at);
  const ahead = addDays(today, settings.aheadDays);
  const occursOn = (item: CountdownItem, date: string) => effectiveDate(item, parseLocalDate(date)) === date;
  const yearsOn = (item: CountdownItem, date: string) => (item.repeat ? yearsSince(item, parseLocalDate(date)) : 0);
  const done = reminded.day === today ? new Set(reminded.ids) : new Set<string>();
  const due: DueReminder[] = [];
  for (const item of items) {
    if (done.has(item.id)) continue;
    if (settings.remindOnDay && occursOn(item, today)) due.push({ item, type: "day", days: 0, date: today, years: yearsOn(item, today) });
    else if (settings.remindAhead && occursOn(item, ahead)) {
      due.push({ item, type: "ahead", days: settings.aheadDays, date: ahead, years: yearsOn(item, ahead) });
    }
  }
  return due;
}

export function mergeReminded(before: Reminded, saved: Reminded, at: number): Reminded {
  return before.day === dateKeyOf(at) ? markReminded(saved, before.ids, at) : saved;
}

export function markReminded(reminded: Reminded, ids: readonly string[], at: number): Reminded {
  const today = dateKeyOf(at);
  const base = reminded.day === today ? reminded.ids : [];
  return { day: today, ids: [...new Set([...base, ...ids])] };
}
