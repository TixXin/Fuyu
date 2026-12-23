import { invoke } from "@tauri-apps/api/core";
import { emit, listen, type UnlistenFn } from "@tauri-apps/api/event";
import { getCurrentWebviewWindow } from "@tauri-apps/api/webviewWindow";
import type { ScheduledTodo, TodoArchive, TodoItem, TodoNote } from "./types";
import { listenIslandEntry } from "../../lib/island-entry/api.ts";

export type SaveTodoResult = {
  filePath: string;
};

export function saveTodoMarkdown(directory: string, date: string, content: string) {
  return invoke<SaveTodoResult>("save_todo_markdown", { directory, date, content });
}

export function getDefaultTodoSaveDirectory() {
  return invoke<string>("get_default_todo_save_directory");
}

export function getLegacyTodoSaveDirectory() {
  return invoke<string>("get_legacy_todo_save_directory");
}

export type TodosData = {
  date: string;
  todos: TodoItem[];
  scheduled: ScheduledTodo[];
  archives: TodoArchive[];
  dailyNote: string;
  notes?: TodoNote[];
  activeTodoId: string | null;
  dailyNoteUpdatedAt?: string;
  tombstones?: TodoTombstone[];
};

export type TodoTombstone = {
  id: string;
  deletedAt: string;
  deviceId: string;
};

export type LocalTodoKeys = {
  "focusd-island-todos": string | null;
  "focusd-island-archives": string | null;
  "focusd-island-scheduled-todos": string | null;
  "focusd-island-daily-note": string | null;
  "focusd-island-active-todo": string | null;
  "focusd-island-current-date": string | null;
  "fuyu-todos-migrated-v1"?: string | null;
};

export type TodosSnapshot = {
  revision: number;
  data: TodosData;
  notice: "reimported" | "restoredBackup" | "restoredOld" | "startedEmpty" | null;
  backupAt?: number;
  keptFile?: string;
};

export type TodosChange = Partial<TodosData> & {
  baseRevision?: number;
  fieldRevisions?: Partial<Record<keyof TodosData, number>>;
};

export type AppliedTodosChange = {
  revision: number;
  conflicts: (keyof TodosData)[];
  updatedFields?: (keyof TodosData)[];
  data: TodosData | null;
};

export type RolloverTodosRequest = {
  expectedDate: string;
  targetDate: string;
  carryOverIncomplete: boolean;
  noteTemplate: string;
  archiveRetentionDays: number;
  holidayAware?: boolean;
  leftBehindScheduled: ScheduledTodo[];
};

export type RolloverTodosResult = {
  rolledOver: boolean;
  revision: number;
  data: TodosData;
  archivedDate?: string;
  archivedTodos: TodoItem[];
  archivedDailyNote: string;
  promotedDue: ScheduledTodo[];
};

const TODOS_CHANGED_EVENT = "todos-changed";
export type TodosChangedPayload = {
  revision: number;
  data: TodosData;
  fields: (keyof TodosData)[];
  reason: string | null;
  completed?: string[];
};

export function listenTodosChanged(onChange: (payload: TodosChangedPayload) => void) {
  return getCurrentWebviewWindow().listen<TodosChangedPayload>(TODOS_CHANGED_EVENT, (event) => onChange(event.payload));
}

export function migrateTodos(keys: LocalTodoKeys, normalized: TodosData) {
  return invoke<TodosSnapshot>("migrate_todos", { keys, normalized });
}

export function getTodosState() {
  return invoke<TodosSnapshot>("get_todos_state");
}

export function applyTodosChange(change: TodosChange) {
  return invoke<AppliedTodosChange>("apply_todos_change", { change });
}

export function rolloverTodosDay(request: RolloverTodosRequest) {
  return invoke<RolloverTodosResult>("rollover_todos_day", { request });
}

export function setTodoHolidayMarks(marks: Record<string, "off" | "work">, holidayAware: boolean) {
  return invoke<void>("set_todo_holiday_marks", { marks, holidayAware });
}

const PLUGIN_HOST_EVENT = "plugin-host-event";
export type TodoHostEventName = "todos.changed" | "note.changed";

export function emitTodoHostEvent(name: TodoHostEventName, payload: Record<string, unknown>) {
  return emit(PLUGIN_HOST_EVENT, { name, payload });
}

export const TODO_QUICK_ADD_SHORTCUT_EVENT = "todo-quick-add-shortcut";
export const TODO_SHORTCUT_STATUS_EVENT = "todo-shortcut-status";

export type TodoShortcutProblem = "invalid" | "taken";

export function listenTodoQuickAddShortcut(handler: () => void): Promise<UnlistenFn> {
  return listenIslandEntry(TODO_QUICK_ADD_SHORTCUT_EVENT, () => handler());
}

export function getTodoShortcutProblem(): Promise<TodoShortcutProblem | null> {
  return invoke<TodoShortcutProblem | null>("get_todo_shortcut_problem");
}

export function listenTodoShortcutProblem(handler: (problem: TodoShortcutProblem | null) => void): Promise<UnlistenFn> {
  return listen<TodoShortcutProblem | null>(TODO_SHORTCUT_STATUS_EVENT, ({ payload }) => handler(payload));
}

export function readNoteImage(path: string) {
  return invoke<string | null>("screenshot_kept_image", { path });
}

export function pinNoteImage(path: string) {
  return invoke<void>("screenshot_history_pin", { path });
}

export type ImportedTodoImage = {
  path: string;
  thumbnail: string | null;
  text: string;
};

export function importTodoImage(bytes: Uint8Array, options?: { fileName?: string; ocr?: boolean }) {
  const headers: Record<string, string> = {};
  if (options?.fileName) headers["x-file-name"] = encodeURIComponent(options.fileName);
  if (options?.ocr === false) headers["x-ocr"] = "false";
  return invoke<ImportedTodoImage>("screenshot_import_kept_image", bytes, { headers });
}

export function pasteTodoClipboardImage(options?: { ocr?: boolean }) {
  return invoke<ImportedTodoImage | null>("screenshot_paste_kept_image", { ocr: options?.ocr ?? true });
}

export function removeTodoImage(path: string) {
  return invoke<boolean>("screenshot_remove_kept_image", { path });
}

export const TODO_NOTIFICATION_OPENED_EVENT = "todo-notification-opened";

export type ForegroundFullscreen = {
  active: boolean;
  onIslandMonitor: boolean;
};

export type ForegroundApp = { process: string; name: string; onIslandMonitor: boolean; maximized: boolean };

export function notifyTodo(tag: string, title: string, body: string) {
  return invoke<boolean>("todo_notify", { tag, title, body });
}

export function listenTodoNotificationOpened(handler: () => void): Promise<UnlistenFn> {
  return listenIslandEntry(TODO_NOTIFICATION_OPENED_EVENT, () => handler());
}

export function getForegroundFullscreen() {
  return invoke<ForegroundFullscreen>("get_foreground_fullscreen");
}

export function getForegroundApp() {
  return invoke<ForegroundApp | null>("get_foreground_app");
}
