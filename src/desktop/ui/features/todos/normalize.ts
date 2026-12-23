import type { LocalTodoKeys, TodosData } from "./api";
import type { ScheduledTodo, TodoArchive, TodoItem } from "./types";
import type { FocusCreditKind } from "./useTodoFocusTimer.ts";
import { getLocalDateString } from "../../utils/date.ts";
import { isInProgress, withoutStart } from "./activeTodos.ts";
import { readProject } from "./project.ts";
import {
  createTodoId,
  isDateString,
  MAX_TODO_NOTE_LENGTH,
  MAX_TODO_SUBTASKS,
  normalizeExternalRef,
  normalizeOptionalToken,
  normalizeScheduledTodo,
  normalizeTimeOfDay,
  normalizeTodoNote,
  normalizeTodoSubtasks,
  sortScheduledTodos,
} from "./schedule.ts";
import { readTags } from "./tags.ts";
import { getLogicalTodoDate } from "./todoPrefs.ts";

export { createTodoId, MAX_TODO_NOTE_LENGTH, MAX_TODO_SUBTASKS, normalizeTodoNote, normalizeTodoSubtasks };
const MAX_FOCUS_MINUTES_TOTAL = 1_000_000;
export const MAX_FOCUS_CREDIT_MINUTES = 600;

export function normalizeTodoFocusMinutes(value: unknown, at?: unknown): { focusMinutes?: number; focusedAt?: number } {
  if (typeof value !== "number" || !Number.isFinite(value)) return {};
  const minutes = Math.min(MAX_FOCUS_MINUTES_TOTAL, Math.floor(value));
  if (minutes <= 0) return {};
  return typeof at === "number" && Number.isFinite(at) && at > 0 ? { focusMinutes: minutes, focusedAt: Math.floor(at) } : { focusMinutes: minutes };
}

export function normalizeTodo(todo: Partial<TodoItem>): TodoItem {
  const entityId = normalizeOptionalToken(todo.entityId);
  const seriesId = normalizeOptionalToken(todo.seriesId);
  const startedAt = typeof todo.startedAt === "number" && Number.isFinite(todo.startedAt) && !todo.completed ? todo.startedAt : undefined;
  const normalizedSubtasks = normalizeTodoSubtasks(todo.subtasks);
  const rawActiveSubtaskId = normalizeOptionalToken(todo.activeSubtaskId);
  const activeSubtaskId =
    startedAt !== undefined &&
    rawActiveSubtaskId &&
    normalizedSubtasks.subtasks?.some((subtask) => subtask.id === rawActiveSubtaskId && !subtask.completed)
      ? rawActiveSubtaskId
      : undefined;
  return {
    id: typeof todo.id === "string" && todo.id ? todo.id : createTodoId(),
    title: todo.title?.trim() ?? "",
    completed: Boolean(todo.completed),
    createdAt: typeof todo.createdAt === "number" ? todo.createdAt : Date.now(),
    ...withProject(todo.project),
    ...readTags(todo),
    ...(isDateString(todo.carriedFrom) ? { carriedFrom: todo.carriedFrom } : {}),
    ...(startedAt !== undefined ? { startedAt } : {}),
    ...(activeSubtaskId ? { activeSubtaskId } : {}),
    ...normalizedSubtasks,
    ...normalizeTodoNote(todo.note),
    ...normalizeTodoFocusMinutes(todo.focusMinutes, todo.focusedAt),
    ...(entityId ? { entityId } : {}),
    ...(seriesId ? { seriesId } : {}),
    ...normalizeTimeOfDay(todo.timeOfDay),
    ...normalizeExternalRef(todo.source, todo.externalId),
  };
}

export function addTodoSubtask(todo: TodoItem, rawTitle: string, id = createTodoId()): TodoItem {
  const title = rawTitle.trim();
  if (!title) return todo;
  const current = todo.subtasks ?? [];
  if (current.length >= MAX_TODO_SUBTASKS) return todo;
  return {
    ...todo,
    subtasks: [...current, { id, title, completed: false }],
  };
}

export function toggleTodoSubtask(
  todo: TodoItem,
  subtaskId: string,
  autoCompleteFromSubtasks = false,
): { todo: TodoItem; autoCompleted: boolean; stoppedActiveSubtask: boolean } {
  const current = todo.subtasks ?? [];
  const target = current.find((subtask) => subtask.id === subtaskId);
  if (!target) return { todo, autoCompleted: false, stoppedActiveSubtask: false };
  const nextCompleted = !target.completed;
  const subtasks = current.map((subtask) => (subtask.id === subtaskId ? { ...subtask, completed: nextCompleted } : subtask));
  const stoppedActiveSubtask = nextCompleted && isInProgress(todo) && todo.activeSubtaskId === subtaskId;
  const shouldAutoComplete =
    autoCompleteFromSubtasks &&
    !todo.completed &&
    nextCompleted &&
    subtasks.length >= 1 &&
    subtasks.every((subtask) => subtask.completed);
  if (shouldAutoComplete) {
    return {
      todo: withoutStart({ ...todo, subtasks, completed: true }),
      autoCompleted: true,
      stoppedActiveSubtask,
    };
  }
  const updated = { ...todo, subtasks };
  return {
    todo: stoppedActiveSubtask ? withoutStart(updated) : updated,
    autoCompleted: false,
    stoppedActiveSubtask,
  };
}

export function deleteTodoSubtask(todo: TodoItem, subtaskId: string): TodoItem {
  const current = todo.subtasks ?? [];
  const subtasks = current.filter((subtask) => subtask.id !== subtaskId);
  if (subtasks.length === current.length) return todo;
  const stoppedActiveSubtask = todo.activeSubtaskId === subtaskId;
  if (subtasks.length === 0) {
    const rest = { ...todo };
    delete rest.subtasks;
    return stoppedActiveSubtask ? withoutStart(rest) : rest;
  }
  const updated = { ...todo, subtasks };
  return stoppedActiveSubtask ? withoutStart(updated) : updated;
}

export function updateTodoNote<T extends Pick<TodoItem, "note">>(todo: T, rawNote: string): T {
  const normalized = normalizeTodoNote(rawNote);
  if (!normalized.note) {
    if (todo.note === undefined) return todo;
    const rest = { ...todo };
    delete rest.note;
    return rest;
  }
  if (todo.note === normalized.note) return todo;
  return { ...todo, note: normalized.note };
}

export function focusMinutesToAdd(todo: Pick<TodoItem, "focusedAt">, minutes: number, now: number): number {
  if (!Number.isFinite(minutes)) return 0;
  const asked = Math.min(MAX_FOCUS_CREDIT_MINUTES, Math.floor(minutes));
  if (asked <= 0) return 0;
  const last = todo.focusedAt;
  if (typeof last !== "number" || !Number.isFinite(last) || last > now) return asked;
  return Math.min(asked, Math.round((now - last) / 60_000));
}

export function addTodoFocusMinutes(todo: TodoItem, minutes: number, now = Date.now()): TodoItem {
  const delta = focusMinutesToAdd(todo, minutes, now);
  if (delta <= 0) return todo;
  const total = Math.min(MAX_FOCUS_MINUTES_TOTAL, (todo.focusMinutes ?? 0) + delta);
  return { ...todo, focusMinutes: total, focusedAt: now };
}

export function creditFocus(todos: TodoItem[], todoId: string, minutes: number, kind: FocusCreditKind, now: number): TodoItem[] {
  const index = todos.findIndex((todo) => todo.id === todoId);
  if (index < 0) return todos;
  const todo = todos[index];
  if (kind === "due" && (todo.completed || !isInProgress(todo))) return todos;
  const credited = addTodoFocusMinutes(todo, minutes, now);
  return credited === todo ? todos : todos.map((item, at) => (at === index ? credited : item));
}

export function withoutFocus<T extends Pick<TodoItem, "focusMinutes" | "focusedAt">>(todo: T): T {
  if (todo.focusMinutes === undefined && todo.focusedAt === undefined) return todo;
  const rest = { ...todo };
  delete rest.focusMinutes;
  delete rest.focusedAt;
  return rest;
}

export function withProject(value: unknown): { project?: string } {
  const project = readProject(value);
  return project ? { project } : {};
}

export function parseScheduledTodos(stored: string | null): ScheduledTodo[] {
  if (!stored) {
    return [];
  }

  try {
    const parsed = JSON.parse(stored) as unknown;

    if (!Array.isArray(parsed)) {
      return [];
    }

    return sortScheduledTodos(
      parsed
        .map((value) => normalizeScheduledTodo((value ?? {}) as Partial<ScheduledTodo>))
        .filter((todo): todo is ScheduledTodo => todo !== null),
    );
  } catch {
    return [];
  }
}

export function parseTodos(stored: string | null): TodoItem[] {
  if (!stored) {
    return [];
  }

  try {
    const parsed = JSON.parse(stored) as Partial<TodoItem>[];

    if (!Array.isArray(parsed)) {
      return [];
    }

    return parsed
      .filter((todo): todo is Partial<TodoItem> => typeof todo === "object" && todo !== null && typeof todo.title === "string" && todo.title.trim().length > 0)
      .map(normalizeTodo);
  } catch {
    return [];
  }
}

export function parseCurrentTodoDate(stored: string | null, dayStartHour = 0) {
  return stored ?? getLogicalTodoDate(new Date(), dayStartHour);
}

export function parseTodoArchives(stored: string | null): TodoArchive[] {
  if (!stored) {
    return [];
  }

  try {
    const parsed = JSON.parse(stored) as Partial<TodoArchive>[];

    if (!Array.isArray(parsed)) {
      return [];
    }

    return parsed
      .filter((archive): archive is Partial<TodoArchive> => typeof archive === "object" && archive !== null && typeof archive.date === "string" && archive.date.length > 0)
      .map((archive) => ({
        date: archive.date ?? getLocalDateString(),
        todos: Array.isArray(archive.todos)
          ? (archive.todos as unknown[])
              .filter(
                (todo): todo is Partial<TodoItem> =>
                  typeof todo === "object" && todo !== null && typeof (todo as Partial<TodoItem>).title === "string" && ((todo as Partial<TodoItem>).title?.trim().length ?? 0) > 0,
              )
              .map(normalizeTodo)
          : [],
        dailyNote:
          typeof archive.dailyNote === "string" ? archive.dailyNote : "",
        savedAt: typeof archive.savedAt === "number" ? archive.savedAt : 0,
        savedToDisk: Boolean(archive.savedToDisk),
        filePath:
          typeof archive.filePath === "string" ? archive.filePath : undefined,
      }))
      .sort((a, b) => b.date.localeCompare(a.date));
  } catch {
    return [];
  }
}

export function normalizeLocalTodoKeys(keys: LocalTodoKeys): TodosData {
  return {
    date: parseCurrentTodoDate(keys["focusd-island-current-date"]),
    todos: parseTodos(keys["focusd-island-todos"]),
    scheduled: parseScheduledTodos(keys["focusd-island-scheduled-todos"]),
    archives: parseTodoArchives(keys["focusd-island-archives"]),
    dailyNote: keys["focusd-island-daily-note"] ?? "",
    activeTodoId: keys["focusd-island-active-todo"] || null,
  };
}
