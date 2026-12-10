import { getLocalDateString } from "../../utils/date.ts";
import { readProject } from "./project.ts";
import { readTags } from "./tags.ts";
import type { ScheduledTodo, TodoItem, TodoSubtask } from "./types";

const DATE_PATTERN = /^\d{4}-\d{2}-\d{2}$/;
const TIME_OF_DAY_PATTERN = /^([01]\d|2[0-3]):([0-5]\d)$/;
const SOURCE_PATTERN = /^[a-z0-9-]{1,32}$/;

export const MAX_TODO_NOTE_LENGTH = 1000;
export const MAX_TODO_SUBTASKS = 50;
export const MAX_EXTERNAL_ID_LENGTH = 128;

export function createTodoId() {
  if (typeof globalThis.crypto?.randomUUID === "function") {
    return globalThis.crypto.randomUUID();
  }

  return `${Date.now()}-${Math.random().toString(36).slice(2)}`;
}

export function normalizeTodoNote(value: unknown): { note?: string } {
  if (typeof value !== "string") return {};
  const collapsed = value.replace(/[\r\n]+/g, " ").trim();
  if (!collapsed) return {};
  const note = Array.from(collapsed).slice(0, MAX_TODO_NOTE_LENGTH).join("").trim();
  return note ? { note } : {};
}

export function normalizeTodoSubtasks(value: unknown): { subtasks?: TodoSubtask[] } {
  if (!Array.isArray(value)) return {};
  const subtasks: TodoSubtask[] = [];
  for (const entry of value) {
    if (!entry || typeof entry !== "object") continue;
    const raw = entry as Record<string, unknown>;
    if (typeof raw.title !== "string") continue;
    const title = raw.title.trim();
    if (!title) continue;
    const id = typeof raw.id === "string" && raw.id.trim() ? raw.id.trim() : createTodoId();
    subtasks.push({ id, title, completed: Boolean(raw.completed) });
    if (subtasks.length >= MAX_TODO_SUBTASKS) break;
  }
  return subtasks.length > 0 ? { subtasks } : {};
}

export function normalizeOptionalToken(value: unknown): string | undefined {
  if (typeof value !== "string") return undefined;
  const trimmed = value.trim();
  return trimmed || undefined;
}

export function normalizeTimeOfDay(value: unknown): { timeOfDay?: string } {
  if (typeof value !== "string") return {};
  const trimmed = value.trim();
  return TIME_OF_DAY_PATTERN.test(trimmed) ? { timeOfDay: trimmed } : {};
}

export function isTodoSource(value: unknown): value is string {
  return typeof value === "string" && SOURCE_PATTERN.test(value);
}

export function isTodoExternalId(value: unknown): value is string {
  if (typeof value !== "string") return false;
  const chars = Array.from(value);
  if (chars.length < 1 || chars.length > MAX_EXTERNAL_ID_LENGTH) return false;
  for (const ch of chars) {
    const code = ch.codePointAt(0) ?? 0;
    if (code <= 0x1f || (code >= 0x7f && code <= 0x9f) || /\s/.test(ch)) return false;
  }
  return true;
}

export function normalizeExternalRef(source: unknown, externalId: unknown): { source?: string; externalId?: string } {
  return isTodoSource(source) && isTodoExternalId(externalId) ? { source, externalId } : {};
}

export function isDateString(value: unknown): value is string {
  if (typeof value !== "string" || !DATE_PATTERN.test(value)) return false;
  const date = new Date(`${value}T00:00:00`);
  return !Number.isNaN(date.getTime()) && getLocalDateString(date) === value;
}

export function addDays(date: string, days: number) {
  const next = new Date(`${date}T00:00:00`);
  next.setDate(next.getDate() + days);
  return getLocalDateString(next);
}

export function sortScheduledTodos(todos: ScheduledTodo[]) {
  return [...todos].sort((a, b) => a.date.localeCompare(b.date) || a.createdAt - b.createdAt);
}

export function splitDueTodos(todos: ScheduledTodo[], date: string) {
  const sorted = sortScheduledTodos(todos);
  return {
    due: sorted.filter((todo) => todo.date <= date),
    later: sorted.filter((todo) => todo.date > date),
  };
}

export function toTodoItems(todos: ScheduledTodo[]): TodoItem[] {
  return todos.map(({ id, title, createdAt, project, note, carriedFrom, subtasks, seriesId, timeOfDay, source, externalId, ...rest }) => {
    const cleanSeriesId = normalizeOptionalToken(seriesId);
    return {
      id,
      title,
      completed: false,
      createdAt,
      ...(project ? { project } : {}),
      ...(isDateString(carriedFrom) ? { carriedFrom } : {}),
      ...normalizeTodoSubtasks(subtasks),
      ...normalizeTodoNote(note),
      ...(cleanSeriesId ? { seriesId: cleanSeriesId } : {}),
      ...normalizeTimeOfDay(timeOfDay),
      ...normalizeExternalRef(source, externalId),
      ...readTags(rest),
    };
  });
}

export function todoItemToScheduled(todo: TodoItem, date: string): ScheduledTodo {
  const cleanSeriesId = normalizeOptionalToken(todo.seriesId);
  return {
    id: todo.id,
    title: todo.title,
    date,
    createdAt: todo.createdAt,
    ...(todo.project ? { project: todo.project } : {}),
    ...(isDateString(todo.carriedFrom) ? { carriedFrom: todo.carriedFrom } : {}),
    ...normalizeTodoSubtasks(todo.subtasks),
    ...normalizeTodoNote(todo.note),
    ...(cleanSeriesId ? { seriesId: cleanSeriesId } : {}),
    ...normalizeTimeOfDay(todo.timeOfDay),
    ...normalizeExternalRef(todo.source, todo.externalId),
    ...readTags(todo),
  };
}

export function normalizeScheduledTodo(value: Partial<ScheduledTodo>): ScheduledTodo | null {
  const title = typeof value.title === "string" ? value.title.trim() : "";
  if (!title || !isDateString(value.date) || typeof value.id !== "string" || !value.id) return null;
  const project = readProject(value.project);
  const seriesId = normalizeOptionalToken(value.seriesId);
  return {
    id: value.id,
    title,
    date: value.date,
    createdAt: typeof value.createdAt === "number" ? value.createdAt : 0,
    ...(project ? { project } : {}),
    ...(isDateString(value.carriedFrom) ? { carriedFrom: value.carriedFrom } : {}),
    ...normalizeTodoSubtasks(value.subtasks),
    ...normalizeTodoNote(value.note),
    ...(seriesId ? { seriesId } : {}),
    ...normalizeTimeOfDay(value.timeOfDay),
    ...normalizeExternalRef(value.source, value.externalId),
    ...readTags(value),
  };
}
