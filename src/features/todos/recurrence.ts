import { getLocalDateString } from "../../utils/date.ts";
import { lunarDate } from "../../utils/lunar.ts";
import { isStatutoryWorkday, type HolidayDayMark } from "../../utils/workday.ts";
import { addDays, isDateString } from "./schedule.ts";
import type { ScheduledTodo, TodoItem, TodoRecurrence, TodoRecurrenceKind } from "./types.ts";

export const TODO_RECURRENCE_KINDS: readonly TodoRecurrenceKind[] = [
  "daily",
  "workdays",
  "weekly",
  "monthly",
  "yearly",
  "lunarYearly",
];

const MAX_RECURRENCE_INTERVAL = 365;
export const MAX_RECURRENCE_REMAINING = 999;
const MAX_WORKDAY_SCAN = 400;
const MAX_LUNAR_YEAR_SCAN = 400;

export function parseRecurrenceRemaining(raw: string): number | null {
  const trimmed = raw.trim();
  if (!/^\d+$/u.test(trimmed)) return null;
  const count = Number(trimmed);
  if (!Number.isSafeInteger(count) || count < 1 || count > MAX_RECURRENCE_REMAINING) return null;
  return count;
}

export function readRecurrence(value: unknown): TodoRecurrence | undefined {
  if (!value || typeof value !== "object") return undefined;
  const raw = value as Record<string, unknown>;
  const kind = TODO_RECURRENCE_KINDS.find((candidate) => candidate === raw.kind);
  if (!kind) return undefined;
  const interval = typeof raw.interval === "number" && Number.isFinite(raw.interval)
    ? Math.max(1, Math.min(MAX_RECURRENCE_INTERVAL, Math.floor(raw.interval)))
    : 1;
  const remaining = typeof raw.remaining === "number" && Number.isFinite(raw.remaining)
    ? Math.max(1, Math.min(MAX_RECURRENCE_REMAINING, Math.floor(raw.remaining)))
    : undefined;
  return { kind, ...(interval > 1 ? { interval } : {}), ...(remaining !== undefined ? { remaining } : {}) };
}

function addMonthsClamped(dateStr: string, months: number): string {
  const base = new Date(`${dateStr}T00:00:00`);
  const year = base.getFullYear();
  const month = base.getMonth() + months;
  const targetDay = base.getDate();
  const firstOfTarget = new Date(year, month, 1);
  const maxDay = new Date(firstOfTarget.getFullYear(), firstOfTarget.getMonth() + 1, 0).getDate();
  const clamped = new Date(firstOfTarget.getFullYear(), firstOfTarget.getMonth(), Math.min(targetDay, maxDay));
  return getLocalDateString(clamped);
}

function lunarOf(dateStr: string) {
  return lunarDate(new Date(`${dateStr}T00:00:00`));
}

function addLunarYears(dateStr: string, years: number): string {
  const anchor = lunarOf(dateStr);
  if (!anchor) return addMonthsClamped(dateStr, 12 * years);
  const month = anchor.month.replace(/^闰/u, "");
  let cursor = addDays(dateStr, 1);
  let remaining = years;
  for (let step = 0; step < MAX_LUNAR_YEAR_SCAN * years; step += 1) {
    const lunar = lunarOf(cursor);
    if (!lunar) break;
    if (lunar.month === month && lunar.day === Math.min(anchor.day, 29)) {
      const next = addDays(cursor, 1);
      const following = lunarOf(next);
      const hit = anchor.day < 30 ? cursor : following?.month === month && following.day === 30 ? next : cursor;
      remaining -= 1;
      if (remaining <= 0) return hit;
      cursor = addDays(hit, 300);
      continue;
    }
    cursor = addDays(cursor, 1);
  }
  return addMonthsClamped(dateStr, 12 * years);
}

export function nextOccurrenceDate(
  fromDate: string,
  recurrence: TodoRecurrence,
  holidayMarks?: ReadonlyMap<string, HolidayDayMark>,
): string {
  if (!isDateString(fromDate)) return fromDate;
  const interval = recurrence.interval && recurrence.interval > 1 ? Math.floor(recurrence.interval) : 1;
  switch (recurrence.kind) {
    case "daily":
      return addDays(fromDate, interval);
    case "weekly":
      return addDays(fromDate, 7 * interval);
    case "monthly":
      return addMonthsClamped(fromDate, interval);
    case "yearly":
      return addMonthsClamped(fromDate, 12 * interval);
    case "lunarYearly":
      return addLunarYears(fromDate, interval);
    case "workdays": {
      let cursor = fromDate;
      let remaining = interval;
      for (let step = 0; step < MAX_WORKDAY_SCAN * interval; step += 1) {
        cursor = addDays(cursor, 1);
        if (isStatutoryWorkday(cursor, holidayMarks)) {
          remaining -= 1;
          if (remaining <= 0) return cursor;
        }
      }
      return addDays(fromDate, 1);
    }
  }
}

function sameRecurrenceCadence(a: TodoRecurrence | undefined, b: TodoRecurrence | undefined): boolean {
  if (!a && !b) return true;
  if (!a || !b) return false;
  return a.kind === b.kind && (a.interval ?? 1) === (b.interval ?? 1);
}

export function sameRecurrence(a: TodoRecurrence | undefined, b: TodoRecurrence | undefined): boolean {
  return sameRecurrenceCadence(a, b) && (a?.remaining ?? undefined) === (b?.remaining ?? undefined);
}

export function nextRecurrence(recurrence: TodoRecurrence): TodoRecurrence | undefined {
  const normalized = readRecurrence(recurrence);
  if (!normalized || normalized.remaining === undefined) return normalized;
  return normalized.remaining > 1 ? { ...normalized, remaining: normalized.remaining - 1 } : undefined;
}

type PendingSchedule = Pick<ScheduledTodo, "date" | "title" | "project" | "recurrence">;

export type RecurrencePlan = {
  title: string;
  date: string;
  project?: string;
  tags: Pick<TodoItem, "priority" | "color"> & { recurrence: TodoRecurrence };
};

export function hasPendingRecurringSchedule(
  scheduled: readonly PendingSchedule[],
  title: string,
  project: string | undefined,
  recurrence: TodoRecurrence,
  afterDate: string,
): boolean {
  const normalizedTitle = title.trim();
  const normalizedProject = project || undefined;
  return scheduled.some(
    (item) =>
      item.date > afterDate &&
      item.title.trim() === normalizedTitle &&
      (item.project || undefined) === normalizedProject &&
      sameRecurrenceCadence(item.recurrence, recurrence),
  );
}

export function planNextOccurrence(
  todo: Pick<TodoItem, "title" | "project" | "priority" | "color" | "recurrence">,
  scheduled: readonly PendingSchedule[],
  fromDate: string,
  holidayMarks?: ReadonlyMap<string, HolidayDayMark>,
): RecurrencePlan | null {
  const { recurrence } = todo;
  if (!recurrence) return null;
  if (hasPendingRecurringSchedule(scheduled, todo.title, todo.project, recurrence, fromDate)) return null;
  const stepped = nextRecurrence(recurrence);
  if (!stepped) return null;
  const date = nextOccurrenceDate(fromDate, stepped, holidayMarks);
  if (date <= fromDate) return null;
  return {
    title: todo.title,
    date,
    ...(todo.project ? { project: todo.project } : {}),
    tags: { priority: todo.priority, color: todo.color, recurrence: stepped },
  };
}

export function recurrencesLeftBehind(
  todos: readonly TodoItem[],
  scheduled: readonly PendingSchedule[],
  fromDate: string,
  holidayMarks?: ReadonlyMap<string, HolidayDayMark>,
): RecurrencePlan[] {
  const plans: RecurrencePlan[] = [];
  for (const todo of todos) {
    if (todo.completed) continue;
    const planned = plans.map(({ title, date, project, tags }) => ({ title, date, project, recurrence: tags.recurrence }));
    const plan = planNextOccurrence(todo, [...scheduled, ...planned], fromDate, holidayMarks);
    if (plan) plans.push(plan);
  }
  return plans;
}
