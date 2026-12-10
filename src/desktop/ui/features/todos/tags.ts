import type { HoverCardLine } from "../../components/IslandHoverCard";
import { normalizeTodoTime, resolveTodoTime, withLeadingTodoTime } from "./leadingTime.ts";
import { readRecurrence } from "./recurrence.ts";
import { isDateString } from "./schedule.ts";
import type { TodoColor, TodoPriority, TodoRecurrence, TodoRecurrenceKind } from "./types.ts";

export const TODO_PRIORITIES: readonly TodoPriority[] = ["high", "medium", "low"];
export const TODO_COLORS: readonly TodoColor[] = ["red", "orange", "yellow", "green", "blue", "purple"];

export const TODO_COLOR_SWATCHES: Record<TodoColor, string> = {
  red: "var(--todo-tag-red)",
  orange: "var(--todo-tag-orange)",
  yellow: "var(--todo-tag-yellow)",
  green: "var(--todo-tag-green)",
  blue: "var(--todo-tag-blue)",
  purple: "var(--todo-tag-purple)",
};

export type TodoTags = {
  priority?: TodoPriority;
  color?: TodoColor;
  recurrence?: TodoRecurrence;
  deadline?: string;
  time?: string;
};

export function readPriority(value: unknown): TodoPriority | undefined {
  return TODO_PRIORITIES.find((priority) => priority === value);
}

export function readColor(value: unknown): TodoColor | undefined {
  return TODO_COLORS.find((color) => color === value);
}

export function readDeadline(value: unknown): string | undefined {
  return isDateString(value) ? value : undefined;
}

export function hasTodoTags(value: { priority?: unknown; color?: unknown; recurrence?: unknown }): boolean {
  return Boolean(readPriority(value.priority) || readColor(value.color) || readRecurrence(value.recurrence));
}

export function readTags(value: { priority?: unknown; color?: unknown; recurrence?: unknown; deadline?: unknown }): TodoTags {
  const priority = readPriority(value.priority);
  const color = readColor(value.color);
  const recurrence = readRecurrence(value.recurrence);
  const deadline = readDeadline(value.deadline);
  return {
    ...(priority ? { priority } : {}),
    ...(color ? { color } : {}),
    ...(recurrence ? { recurrence } : {}),
    ...(deadline ? { deadline } : {}),
  };
}

export function withTags<T extends TodoTags & { title: string; timeOfDay?: string }>(todo: T, tags: TodoTags): T {
  const { time, ...rest } = tags;
  const next = { ...todo, ...rest };
  delete next.time;
  if ("time" in tags) {
    next.title = withLeadingTodoTime(todo.title, time);
    if (time === undefined) {
      delete next.timeOfDay;
    } else if ("timeOfDay" in todo) {
      const normalized = normalizeTodoTime(time);
      if (normalized) next.timeOfDay = normalized;
    }
  }
  if (!readPriority(next.priority)) delete next.priority;
  if (!readColor(next.color)) delete next.color;
  const recurrence = readRecurrence(next.recurrence);
  if (recurrence) next.recurrence = recurrence;
  else delete next.recurrence;
  const deadline = readDeadline(next.deadline);
  if (deadline) next.deadline = deadline;
  else delete next.deadline;
  return next;
}

export type TodoTagHoverText = {
  priority: Record<TodoPriority, string>;
  color: Record<TodoColor, string>;
  recurrence: Record<TodoRecurrenceKind, string>;
  recurrenceEvery: Record<TodoRecurrenceKind, (interval: number) => string>;
  recurrenceOnWeekdays?: (weekdays: readonly number[], interval: number) => string;
  recurrenceOnMonthDay?: (day: number, interval: number) => string;
  recurrenceOnYearDate?: (month: number, day: number, interval: number) => string;
  recurrenceOnLunarDate?: (month: number, day: number, interval: number) => string;
  hoverColor: (colorName: string) => string;
  hoverTime: (time: string) => string;
  hoverDeadline: (date: string) => string;
};

export function formatRecurrenceSummary(
  recurrence: TodoRecurrence | undefined,
  summaryText: {
    weekdays: (weekdays: readonly number[]) => string;
    monthDay: (day: number) => string;
    yearDate: (month: number, day: number) => string;
    lunarDate: (month: number, day: number) => string;
  },
): string | null {
  const normalized = readRecurrence(recurrence);
  if (!normalized) return null;
  if (normalized.kind === "weekly" && normalized.weekdays?.length) {
    return summaryText.weekdays(normalized.weekdays);
  }
  if (normalized.kind === "monthly" && normalized.monthDay !== undefined) {
    return summaryText.monthDay(normalized.monthDay);
  }
  if (normalized.kind === "yearly" && normalized.month !== undefined && normalized.monthDay !== undefined) {
    return summaryText.yearDate(normalized.month, normalized.monthDay);
  }
  if (normalized.kind === "lunarYearly" && normalized.month !== undefined && normalized.monthDay !== undefined) {
    return summaryText.lunarDate(normalized.month, normalized.monthDay);
  }
  return null;
}

export function formatRecurrenceHoverLine(recurrence: TodoRecurrence, text: TodoTagHoverText): string {
  const interval = recurrence.interval ?? 1;
  if (recurrence.kind === "weekly" && recurrence.weekdays?.length && text.recurrenceOnWeekdays) {
    return text.recurrenceOnWeekdays(recurrence.weekdays, interval);
  }
  if (recurrence.kind === "monthly" && recurrence.monthDay !== undefined && text.recurrenceOnMonthDay) {
    return text.recurrenceOnMonthDay(recurrence.monthDay, interval);
  }
  if (recurrence.kind === "yearly" && recurrence.month !== undefined && recurrence.monthDay !== undefined && text.recurrenceOnYearDate) {
    return text.recurrenceOnYearDate(recurrence.month, recurrence.monthDay, interval);
  }
  if (recurrence.kind === "lunarYearly" && recurrence.month !== undefined && recurrence.monthDay !== undefined && text.recurrenceOnLunarDate) {
    return text.recurrenceOnLunarDate(recurrence.month, recurrence.monthDay, interval);
  }
  return interval > 1 ? text.recurrenceEvery[recurrence.kind](interval) : text.recurrence[recurrence.kind];
}

export function todoTagHoverLines(
  todo: { title: string; timeOfDay?: unknown; priority?: unknown; color?: unknown; recurrence?: unknown; deadline?: unknown; time?: unknown },
  text: TodoTagHoverText,
): HoverCardLine[] {
  const priority = readPriority(todo.priority);
  const color = readColor(todo.color);
  const recurrence = readRecurrence(todo.recurrence);
  if (!priority && !color && !recurrence) return [];
  const lines: HoverCardLine[] = [];
  if (priority) lines.push({ text: text.priority[priority] });
  if (color) lines.push({ text: text.hoverColor(text.color[color]), color: TODO_COLOR_SWATCHES[color] });
  if (recurrence) {
    lines.push({ text: formatRecurrenceHoverLine(recurrence, text) });
  }
  const resolved = resolveTodoTime({
    title: todo.title,
    timeOfDay: typeof todo.timeOfDay === "string" ? todo.timeOfDay : undefined,
  });
  const timeKey = resolved?.timeKey ?? (typeof todo.time === "string" ? normalizeTodoTime(todo.time) : null);
  if (timeKey) lines.push({ text: text.hoverTime(timeKey) });
  const deadline = readDeadline(todo.deadline);
  if (deadline) lines.push({ text: text.hoverDeadline(deadline) });
  return lines;
}
