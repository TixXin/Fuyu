import type { ScheduledTodo, TodoArchive, TodoItem, TodoNote } from "./types";
import type { LocalTodoKeys } from "./api";
import { readJson, readString, removeItem, writeJson, writeString } from "../../lib/storage.ts";
import { normalizeTodoNotes, parseTodoNotes } from "./notes.ts";
import {
  createTodoId,
  normalizeTodo,
  parseCurrentTodoDate,
  parseScheduledTodos,
  parseTodoArchives,
  parseTodos,
} from "./normalize.ts";
import { normalizeTodoPrefs, type TodoPrefs } from "./todoPrefs.ts";
import { queueTodoChange, todoFileData } from "./todoStore.ts";

export { createTodoId, normalizeTodo };

export const SCHEDULED_TODOS_STORAGE_KEY = "fuyu-scheduled-todos";
export const TODOS_STORAGE_KEY = "fuyu-todos";
export const ACTIVE_TODO_STORAGE_KEY = "fuyu-active-todo";
export const TODO_DATE_STORAGE_KEY = "fuyu-current-date";
export const TODO_ARCHIVE_STORAGE_KEY = "fuyu-archives";
export const DAILY_NOTE_STORAGE_KEY = "fuyu-daily-note";
export const TODO_NOTES_STORAGE_KEY = "fuyu-notes";
export const TODO_NOTES_SEEDED_STORAGE_KEY = "fuyu-notes-seeded-v1";
export const TODOS_MIGRATED_STORAGE_KEY = "fuyu-todos-migrated-v1";
export const TODO_SAVE_DIRECTORY_STORAGE_KEY = "fuyu-save-directory";
export const TODO_LAST_SAVED_SIGNATURE_STORAGE_KEY =
  "fuyu-last-saved-signature";
export const TODO_PREFS_STORAGE_KEY = "fuyu-todo-prefs";
export const TODO_REMINDER_SEEN_STORAGE_KEY = "fuyu-todo-reminder-seen";

export function loadTodoReminderSeen(): unknown {
  return readJson(TODO_REMINDER_SEEN_STORAGE_KEY);
}

export function saveTodoReminderSeen(value: unknown) {
  return writeJson(TODO_REMINDER_SEEN_STORAGE_KEY, value);
}

export function loadTodoPrefs(): TodoPrefs {
  return normalizeTodoPrefs(readJson(TODO_PREFS_STORAGE_KEY));
}

export function saveTodoPrefs(prefs: TodoPrefs) {
  return writeJson(TODO_PREFS_STORAGE_KEY, normalizeTodoPrefs(prefs));
}

export function readLocalTodoKeys(): LocalTodoKeys {
  return {
    "focusd-island-todos": readString(TODOS_STORAGE_KEY),
    "focusd-island-archives": readString(TODO_ARCHIVE_STORAGE_KEY),
    "focusd-island-scheduled-todos": readString(SCHEDULED_TODOS_STORAGE_KEY),
    "focusd-island-daily-note": readString(DAILY_NOTE_STORAGE_KEY),
    "focusd-island-active-todo": readString(ACTIVE_TODO_STORAGE_KEY),
    "focusd-island-current-date": readString(TODO_DATE_STORAGE_KEY),
    "fuyu-todos-migrated-v1": readString(TODOS_MIGRATED_STORAGE_KEY),
  };
}

export function markTodosMigrated() {
  writeString(TODOS_MIGRATED_STORAGE_KEY, JSON.stringify({ at: Date.now() }));
}

export function loadScheduledTodos(): ScheduledTodo[] {
  return todoFileData()?.scheduled ?? parseScheduledTodos(readString(SCHEDULED_TODOS_STORAGE_KEY));
}

export function saveScheduledTodos(todos: ScheduledTodo[]) {
  if (todoFileData()) queueTodoChange({ scheduled: parseScheduledTodos(JSON.stringify(todos)) });
  else writeString(SCHEDULED_TODOS_STORAGE_KEY, JSON.stringify(todos));
}

export function loadTodos(): TodoItem[] {
  return todoFileData()?.todos ?? parseTodos(readString(TODOS_STORAGE_KEY));
}

export function loadActiveTodoId() {
  const file = todoFileData();
  return file ? file.activeTodoId : readString(ACTIVE_TODO_STORAGE_KEY);
}

export function loadCurrentTodoDate(dayStartHour = 0) {
  return todoFileData()?.date ?? parseCurrentTodoDate(readString(TODO_DATE_STORAGE_KEY), dayStartHour);
}

export function loadTodoArchives(): TodoArchive[] {
  return todoFileData()?.archives ?? parseTodoArchives(readString(TODO_ARCHIVE_STORAGE_KEY));
}

export function loadSaveDirectory() {
  return readString(TODO_SAVE_DIRECTORY_STORAGE_KEY) ?? "";
}

export function loadDailyNote() {
  return todoFileData()?.dailyNote ?? readString(DAILY_NOTE_STORAGE_KEY) ?? "";
}

export function loadTodoNotes(): TodoNote[] {
  const file = todoFileData();
  if (file) return normalizeTodoNotes(file.notes ?? []);
  return parseTodoNotes(readString(TODO_NOTES_STORAGE_KEY));
}

export function isTodoNotesSeeded() {
  return readString(TODO_NOTES_SEEDED_STORAGE_KEY) !== null;
}

export function markTodoNotesSeeded() {
  writeString(TODO_NOTES_SEEDED_STORAGE_KEY, "1");
}

export function saveSaveDirectory(directory: string) {
  return writeString(TODO_SAVE_DIRECTORY_STORAGE_KEY, directory);
}

export function hasStoredSaveDirectory() {
  return readString(TODO_SAVE_DIRECTORY_STORAGE_KEY) !== null;
}

export function saveTodos(todos: TodoItem[]) {
  if (todoFileData()) queueTodoChange({ todos: parseTodos(JSON.stringify(todos)) });
  else writeString(TODOS_STORAGE_KEY, JSON.stringify(todos));
}

export function saveActiveTodoId(activeTodoId: string | null) {
  if (todoFileData()) {
    queueTodoChange({ activeTodoId: activeTodoId || null });
    return;
  }

  if (activeTodoId) {
    writeString(ACTIVE_TODO_STORAGE_KEY, activeTodoId);
    return;
  }

  removeItem(ACTIVE_TODO_STORAGE_KEY);
}

export function saveDailyNote(dailyNote: string) {
  if (todoFileData()) queueTodoChange({ dailyNote });
  else writeString(DAILY_NOTE_STORAGE_KEY, dailyNote);
}

export function saveTodoNotes(notes: TodoNote[]) {
  const cleaned = normalizeTodoNotes(notes);
  if (todoFileData()) queueTodoChange({ notes: cleaned });
  else writeString(TODO_NOTES_STORAGE_KEY, JSON.stringify(cleaned));
}

export function saveCurrentTodoDate(date: string) {
  if (todoFileData()) queueTodoChange({ date });
  else writeString(TODO_DATE_STORAGE_KEY, date);
}

export function saveTodoArchives(archives: TodoArchive[]) {
  if (todoFileData()) queueTodoChange({ archives: parseTodoArchives(JSON.stringify(archives)) });
  else writeString(TODO_ARCHIVE_STORAGE_KEY, JSON.stringify(archives));
}

export function loadLastSavedSignature() {
  return readString(TODO_LAST_SAVED_SIGNATURE_STORAGE_KEY);
}

export function saveLastSavedSignature(signature: string) {
  writeString(TODO_LAST_SAVED_SIGNATURE_STORAGE_KEY, signature);
}

export function clearLastSavedSignature() {
  removeItem(TODO_LAST_SAVED_SIGNATURE_STORAGE_KEY);
}
