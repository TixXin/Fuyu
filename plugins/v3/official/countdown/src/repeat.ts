export type RepeatRule = { every: "month" } | { every: "week"; weekdays: number[] };
export type RepeatMode = "none" | "year" | "month" | "week";

export const WEEK_ORDER = [1, 2, 3, 4, 5, 6, 0] as const;

const pad = (value: number) => String(value).padStart(2, "0");

export function cleanWeekdays(raw: unknown): number[] {
  return Array.isArray(raw) ? WEEK_ORDER.filter((day) => raw.includes(day)) : [];
}

export function cleanRepeatRule(raw: unknown): RepeatRule | null {
  if (!raw || typeof raw !== "object") return null;
  const source = raw as Record<string, unknown>;
  if (source.every === "month") return { every: "month" };
  if (source.every !== "week") return null;
  const weekdays = cleanWeekdays(source.weekdays);
  return weekdays.length > 0 ? { every: "week", weekdays } : null;
}

export function repeatModeOf(item: { repeat?: boolean; repeatRule?: RepeatRule }): RepeatMode {
  return item.repeatRule?.every ?? (item.repeat ? "year" : "none");
}

export function addDays(dateKey: string, days: number): string {
  const [y, m, d] = dateKey.split("-").map(Number);
  return new Date(Date.UTC(y, m - 1, d + days)).toISOString().slice(0, 10);
}

export function weekdayOf(dateKey: string): number {
  const [y, m, d] = dateKey.split("-").map(Number);
  return new Date(Date.UTC(y, m - 1, d)).getUTCDay();
}

export function monthDayIn(dateKey: string, year: number, month: number): string {
  const last = new Date(Date.UTC(year, month, 0)).getUTCDate();
  return `${year}-${pad(month)}-${pad(Math.min(Number(dateKey.slice(8)), last))}`;
}

export function nextWeekday(fromKey: string, weekdays: readonly number[]): string {
  for (let i = 0; i < 7; i += 1) {
    const candidate = addDays(fromKey, i);
    if (weekdays.includes(weekdayOf(candidate))) return candidate;
  }
  return fromKey;
}

export function nextByRule(dateKey: string, rule: RepeatRule, todayKey: string): string {
  if (rule.every === "week") return nextWeekday(dateKey > todayKey ? dateKey : todayKey, rule.weekdays);
  if (dateKey >= todayKey) return dateKey;
  const [year, month] = todayKey.split("-").map(Number);
  const thisMonth = monthDayIn(dateKey, year, month);
  if (thisMonth >= todayKey) return thisMonth;
  return month === 12 ? monthDayIn(dateKey, year + 1, 1) : monthDayIn(dateKey, year, month + 1);
}
