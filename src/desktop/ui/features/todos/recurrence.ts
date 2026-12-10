import { getLocalDateString } from "../../utils/date.ts";
import { lunarDate, lunarMonthDays, lunarParts, lunarToSolar } from "../../utils/lunar.ts";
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
export const SOLAR_MONTH_MAX_DAYS = [31, 29, 31, 30, 31, 30, 31, 31, 30, 31, 30, 31] as const;
export const LUNAR_MONTH_MAX_DAY = 30;
const MAX_WORKDAY_SCAN = 400;
const MAX_LUNAR_YEAR_SCAN = 400;

export function parseRecurrenceRemaining(raw: string): number | null {
  const trimmed = raw.trim();
  if (!/^\d+$/u.test(trimmed)) return null;
  const count = Number(trimmed);
  if (!Number.isSafeInteger(count) || count < 1 || count > MAX_RECURRENCE_REMAINING) return null;
  return count;
}

function readIntInRange(value: unknown, min: number, max: number): number | undefined {
  return typeof value === "number" && Number.isInteger(value) && value >= min && value <= max ? value : undefined;
}

function readWeekdays(value: unknown): number[] | undefined {
  if (!Array.isArray(value)) return undefined;
  const valid = [...new Set(value.filter((item): item is number => readIntInRange(item, 1, 7) !== undefined))].sort((a, b) => a - b);
  return valid.length > 0 ? valid : undefined;
}

function readRecurrenceAnchor(kind: TodoRecurrenceKind, raw: Record<string, unknown>): Pick<TodoRecurrence, "weekdays" | "month" | "monthDay"> {
  if (kind === "weekly") {
    const weekdays = readWeekdays(raw.weekdays);
    return weekdays ? { weekdays } : {};
  }
  if (kind === "monthly") {
    const monthDay = readIntInRange(raw.monthDay, 1, 31);
    return monthDay !== undefined ? { monthDay } : {};
  }
  if (kind === "yearly" || kind === "lunarYearly") {
    const month = readIntInRange(raw.month, 1, 12);
    if (month === undefined) return {};
    const maxDay = kind === "yearly" ? SOLAR_MONTH_MAX_DAYS[month - 1] : LUNAR_MONTH_MAX_DAY;
    const monthDay = readIntInRange(raw.monthDay, 1, maxDay);
    return monthDay !== undefined ? { month, monthDay } : {};
  }
  return {};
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
  return {
    kind,
    ...(interval > 1 ? { interval } : {}),
    ...(remaining !== undefined ? { remaining } : {}),
    ...readRecurrenceAnchor(kind, raw),
  };
}

function isoWeekdayOf(dateStr: string): number {
  const day = new Date(`${dateStr}T00:00:00`).getDay();
  return day === 0 ? 7 : day;
}

function clampedMonthDate(year: number, monthIndex0: number, targetDay: number): string {
  const firstOfTarget = new Date(year, monthIndex0, 1);
  const maxDay = new Date(firstOfTarget.getFullYear(), firstOfTarget.getMonth() + 1, 0).getDate();
  const clamped = new Date(firstOfTarget.getFullYear(), firstOfTarget.getMonth(), Math.min(targetDay, maxDay));
  return getLocalDateString(clamped);
}

function addMonthsClamped(dateStr: string, months: number): string {
  const base = new Date(`${dateStr}T00:00:00`);
  return clampedMonthDate(base.getFullYear(), base.getMonth() + months, base.getDate());
}

function lunarOf(dateStr: string) {
  return lunarDate(new Date(`${dateStr}T00:00:00`));
}

function clampedLunarDate(year: number, month: number, targetDay: number): string | null {
  const maxDay = lunarMonthDays(year, month, false);
  if (maxDay <= 0) return null;
  const clamped = lunarToSolar(year, month, Math.min(targetDay, maxDay), false);
  return clamped ? getLocalDateString(clamped) : null;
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
  const normalized = readRecurrence(recurrence);
  if (!normalized) return fromDate;
  const interval = normalized.interval ?? 1;
  switch (normalized.kind) {
    case "daily":
      return addDays(fromDate, interval);
    case "weekly": {
      if (!normalized.weekdays) return addDays(fromDate, 7 * interval);
      const currentIso = isoWeekdayOf(fromDate);
      const laterThisWeek = normalized.weekdays.find((day) => day > currentIso);
      if (laterThisWeek !== undefined) return addDays(fromDate, laterThisWeek - currentIso);
      const mondayOfWeek = addDays(fromDate, 1 - currentIso);
      return addDays(mondayOfWeek, 7 * interval + (normalized.weekdays[0] - 1));
    }
    case "monthly": {
      if (normalized.monthDay === undefined) return addMonthsClamped(fromDate, interval);
      const base = new Date(`${fromDate}T00:00:00`);
      const thisMonth = clampedMonthDate(base.getFullYear(), base.getMonth(), normalized.monthDay);
      if (thisMonth > fromDate) return thisMonth;
      return clampedMonthDate(base.getFullYear(), base.getMonth() + interval, normalized.monthDay);
    }
    case "yearly": {
      if (normalized.month === undefined || normalized.monthDay === undefined) {
        return addMonthsClamped(fromDate, 12 * interval);
      }
      const baseYear = new Date(`${fromDate}T00:00:00`).getFullYear();
      const thisYear = clampedMonthDate(baseYear, normalized.month - 1, normalized.monthDay);
      if (thisYear > fromDate) return thisYear;
      return clampedMonthDate(baseYear + interval, normalized.month - 1, normalized.monthDay);
    }
    case "lunarYearly": {
      if (normalized.month === undefined || normalized.monthDay === undefined) {
        return addLunarYears(fromDate, interval);
      }
      const parts = lunarParts(new Date(`${fromDate}T00:00:00`));
      if (!parts) return addLunarYears(fromDate, interval);
      const thisYear = clampedLunarDate(parts.year, normalized.month, normalized.monthDay);
      if (thisYear && thisYear > fromDate) return thisYear;
      return clampedLunarDate(parts.year + interval, normalized.month, normalized.monthDay) ?? addLunarYears(fromDate, interval);
    }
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

function sameWeekdays(a: readonly number[] | undefined, b: readonly number[] | undefined): boolean {
  if (!a?.length && !b?.length) return true;
  if (!a?.length || !b?.length || a.length !== b.length) return false;
  return a.every((day, index) => day === b[index]);
}

export function sameRecurrenceAnchor(a: TodoRecurrence | undefined, b: TodoRecurrence | undefined): boolean {
  const left = readRecurrence(a);
  const right = readRecurrence(b);
  if (!left || !right) return !left && !right;
  return (
    left.kind === right.kind &&
    left.month === right.month &&
    left.monthDay === right.monthDay &&
    sameWeekdays(left.weekdays, right.weekdays)
  );
}

function sameRecurrenceCadence(a: TodoRecurrence | undefined, b: TodoRecurrence | undefined): boolean {
  return sameRecurrenceAnchor(a, b) && (readRecurrence(a)?.interval ?? 1) === (readRecurrence(b)?.interval ?? 1);
}

export function alignToRecurrenceAnchor(date: string, recurrence: TodoRecurrence | undefined): string {
  const normalized = readRecurrence(recurrence);
  if (!isDateString(date) || !normalized || (!normalized.weekdays && normalized.monthDay === undefined)) return date;
  const { kind, weekdays, month, monthDay } = normalized;
  const anchorOnly: TodoRecurrence = {
    kind,
    ...(weekdays ? { weekdays } : {}),
    ...(month !== undefined ? { month } : {}),
    ...(monthDay !== undefined ? { monthDay } : {}),
  };
  return nextOccurrenceDate(addDays(date, -1), anchorOnly);
}

export function sameRecurrence(a: TodoRecurrence | undefined, b: TodoRecurrence | undefined): boolean {
  return sameRecurrenceCadence(a, b) && (readRecurrence(a)?.remaining ?? undefined) === (readRecurrence(b)?.remaining ?? undefined);
}

export function nextRecurrence(recurrence: TodoRecurrence): TodoRecurrence | undefined {
  const normalized = readRecurrence(recurrence);
  if (!normalized || normalized.remaining === undefined) return normalized;
  return normalized.remaining > 1 ? { ...normalized, remaining: normalized.remaining - 1 } : undefined;
}

type PendingSchedule = Pick<ScheduledTodo, "date" | "title" | "project" | "recurrence" | "seriesId">;

export type RecurrencePlan = {
  title: string;
  date: string;
  project?: string;
  seriesId?: string;
  timeOfDay?: string;
  tags: Pick<TodoItem, "priority" | "color"> & { recurrence: TodoRecurrence };
};

function cleanToken(value: string | undefined): string | undefined {
  const trimmed = typeof value === "string" ? value.trim() : "";
  return trimmed || undefined;
}

export function hasPendingRecurringSchedule(
  scheduled: readonly PendingSchedule[],
  title: string,
  project: string | undefined,
  recurrence: TodoRecurrence,
  afterDate: string,
  seriesId?: string,
): boolean {
  const normalizedTitle = title.trim();
  const normalizedProject = project || undefined;
  const todoSeries = cleanToken(seriesId);
  return scheduled.some((item) => {
    if (item.date <= afterDate) return false;
    const itemSeries = cleanToken(item.seriesId);
    if (todoSeries && itemSeries) return itemSeries === todoSeries;
    return (
      item.title.trim() === normalizedTitle &&
      (item.project || undefined) === normalizedProject &&
      sameRecurrenceCadence(item.recurrence, recurrence)
    );
  });
}

export function planNextOccurrence(
  todo: Pick<TodoItem, "title" | "project" | "priority" | "color" | "recurrence" | "seriesId" | "timeOfDay">,
  scheduled: readonly PendingSchedule[],
  fromDate: string,
  holidayMarks?: ReadonlyMap<string, HolidayDayMark>,
): RecurrencePlan | null {
  const { recurrence } = todo;
  if (!recurrence) return null;
  const seriesId = cleanToken(todo.seriesId);
  if (hasPendingRecurringSchedule(scheduled, todo.title, todo.project, recurrence, fromDate, seriesId)) return null;
  const stepped = nextRecurrence(recurrence);
  if (!stepped) return null;
  const date = nextOccurrenceDate(fromDate, stepped, holidayMarks);
  if (date <= fromDate) return null;
  const timeOfDay = cleanToken(todo.timeOfDay);
  return {
    title: todo.title,
    date,
    ...(todo.project ? { project: todo.project } : {}),
    ...(seriesId ? { seriesId } : {}),
    ...(timeOfDay ? { timeOfDay } : {}),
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
    const planned = plans.map(({ title, date, project, seriesId, tags }) => ({
      title,
      date,
      project,
      ...(seriesId ? { seriesId } : {}),
      recurrence: tags.recurrence,
    }));
    const plan = planNextOccurrence(todo, [...scheduled, ...planned], fromDate, holidayMarks);
    if (plan) plans.push(plan);
  }
  return plans;
}
