import type { CalendarEvent } from "./api";
import type { WeekStartsOn } from "./calendarPrefs.ts";
import { dayMark, eventsOn, namesTheDay, resolveWeekStart, startOfDay, type DayMark } from "./monthView.ts";

export type WeekDayBucket = {
  day: number;
  allDay: CalendarEvent[];
  timed: CalendarEvent[];
  mark: DayMark | null;
};

export function weekStartOf(ms: number, weekStartsOn: WeekStartsOn = "auto"): number {
  const day = new Date(startOfDay(ms));
  const sundayFirst = resolveWeekStart(weekStartsOn) === "sunday";
  const offset = sundayFirst ? day.getDay() : (day.getDay() + 6) % 7;
  return new Date(day.getFullYear(), day.getMonth(), day.getDate() - offset).getTime();
}

export function weekDays(weekStart: number): number[] {
  const start = new Date(startOfDay(weekStart));
  return Array.from({ length: 7 }, (_, index) =>
    new Date(start.getFullYear(), start.getMonth(), start.getDate() + index).getTime(),
  );
}

export function shiftWeek(weekStart: number, deltaWeeks: number): number {
  const start = new Date(startOfDay(weekStart));
  return new Date(start.getFullYear(), start.getMonth(), start.getDate() + deltaWeeks * 7).getTime();
}

export function weekDayBuckets(events: readonly CalendarEvent[], days: readonly number[]): WeekDayBucket[] {
  return days.map((day) => {
    const raw = eventsOn(events, day);
    const mark = dayMark(raw);
    const visible = raw.filter((event) => !namesTheDay(event));
    const allDay = visible.filter((event) => event.allDay);
    const timed = visible.filter((event) => !event.allDay).sort((a, b) => a.startMs - b.startMs);
    return { day, allDay, timed, mark };
  });
}
