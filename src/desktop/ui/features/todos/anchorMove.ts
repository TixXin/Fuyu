import { alignToRecurrenceAnchor, sameRecurrenceAnchor } from "./recurrence.ts";
import { normalizeExternalRef, normalizeOptionalToken, normalizeTimeOfDay, normalizeTodoNote, normalizeTodoSubtasks } from "./schedule.ts";
import { readTags, withTags, type TodoTags } from "./tags.ts";
import type { ScheduledTodo, TodoItem, TodoRecurrence } from "./types.ts";

export function anchorShiftedDate(
  previous: TodoRecurrence | undefined,
  next: TodoRecurrence | undefined,
  date: string,
): string | null {
  if (!next || sameRecurrenceAnchor(previous, next)) return null;
  const aligned = alignToRecurrenceAnchor(date, next);
  return aligned !== date ? aligned : null;
}

function belongsToToday(todo: TodoItem): boolean {
  return (
    todo.completed ||
    todo.startedAt !== undefined ||
    Boolean(todo.focusMinutes) ||
    Boolean(todo.subtasks?.some((subtask) => subtask.completed))
  );
}

export function rescheduleTaggedTodo(todo: TodoItem, tags: TodoTags, today: string): ScheduledTodo | null {
  if (!("recurrence" in tags) || belongsToToday(todo)) return null;
  const tagged = withTags(todo, tags);
  const date = anchorShiftedDate(todo.recurrence, tagged.recurrence, today);
  if (!date) return null;
  const seriesId = normalizeOptionalToken(tagged.seriesId);
  return {
    id: tagged.id,
    title: tagged.title,
    date,
    createdAt: tagged.createdAt,
    ...(tagged.project ? { project: tagged.project } : {}),
    ...normalizeTodoSubtasks(tagged.subtasks),
    ...normalizeTodoNote(tagged.note),
    ...(seriesId ? { seriesId } : {}),
    ...normalizeTimeOfDay(tagged.timeOfDay),
    ...normalizeExternalRef(tagged.source, tagged.externalId),
    ...readTags(tagged),
  };
}

export function retagScheduledTodo(todo: ScheduledTodo, tags: TodoTags): ScheduledTodo {
  const tagged = withTags(todo, tags);
  if (!("recurrence" in tags)) return tagged;
  const date = anchorShiftedDate(todo.recurrence, tagged.recurrence, todo.date);
  return date ? { ...tagged, date } : tagged;
}
