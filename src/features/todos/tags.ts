import { withLeadingTodoTime } from "./leadingTime.ts";
import { readRecurrence } from "./recurrence.ts";
import { isDateString } from "./schedule.ts";
import type { TodoColor, TodoPriority, TodoRecurrence } from "./types.ts";

export const TODO_PRIORITIES: readonly TodoPriority[] = ["high", "medium", "low"];
export const TODO_COLORS: readonly TodoColor[] = ["red", "orange", "yellow", "green", "blue", "purple"];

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
