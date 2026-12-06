import type { HoverCardLine } from "../../components/IslandHoverCard";
import { normalizeTodoTime, parseLeadingTodoTime, withLeadingTodoTime } from "./leadingTime.ts";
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

export function withTags<T extends TodoTags & { title: string }>(todo: T, tags: TodoTags): T {
  const { time, ...rest } = tags;
  const next = { ...todo, ...rest };
  delete next.time;
  if ("time" in tags) next.title = withLeadingTodoTime(todo.title, time);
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
  hoverColor: (colorName: string) => string;
  hoverTime: (time: string) => string;
  hoverDeadline: (date: string) => string;
};

export function todoTagHoverLines(
  todo: { title: string; priority?: unknown; color?: unknown; recurrence?: unknown; deadline?: unknown; time?: unknown },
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
    const interval = recurrence.interval ?? 1;
    lines.push({ text: interval > 1 ? text.recurrenceEvery[recurrence.kind](interval) : text.recurrence[recurrence.kind] });
  }
  const timeKey = parseLeadingTodoTime(todo.title)?.timeKey ?? (typeof todo.time === "string" ? normalizeTodoTime(todo.time) : null);
  if (timeKey) lines.push({ text: text.hoverTime(timeKey) });
  const deadline = readDeadline(todo.deadline);
  if (deadline) lines.push({ text: text.hoverDeadline(deadline) });
  return lines;
}
