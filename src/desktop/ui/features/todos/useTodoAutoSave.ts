import { useEffect, useRef } from "react";
import { getTodoSignature, type TodoMarkdownOptions } from "./markdown.ts";
import { hasNoteContent } from "./newTodoDefaults.ts";
import { loadLastSavedSignature } from "./storage.ts";
import type { SaveState, TodoItem } from "./types.ts";

type TodoAutoSaveOptions = {
  enabled?: boolean;
  currentTodoDate: string;
  todos: TodoItem[];
  dailyNote: string;
  saveDirectory: string;
  markdownOptions?: TodoMarkdownOptions;
  noteTemplate?: string;
  saveTodosToDisk: (date: string, todoList: TodoItem[], nextDailyNote: string) => Promise<unknown>;
  refreshTodayArchive?: (date: string, todoList: TodoItem[], nextDailyNote: string) => void;
  setSaveState: (state: SaveState) => void;
};

export function useTodoAutoSave({
  enabled = true,
  currentTodoDate,
  todos,
  dailyNote,
  saveDirectory,
  markdownOptions,
  noteTemplate = "",
  saveTodosToDisk,
  refreshTodayArchive,
  setSaveState,
}: TodoAutoSaveOptions) {
  const autoSaveTimer = useRef<number | null>(null);
  const autoSaveRequestId = useRef(0);
  const didHydrateAutoSave = useRef(false);

  useEffect(() => {
    if (!enabled) return;
    if (!didHydrateAutoSave.current) {
      didHydrateAutoSave.current = true;
      return;
    }

    if (autoSaveTimer.current !== null) {
      window.clearTimeout(autoSaveTimer.current);
      autoSaveTimer.current = null;
    }

    const signature = getTodoSignature(currentTodoDate, todos, dailyNote, markdownOptions);
    const lastSavedSignature = loadLastSavedSignature();

    if (signature === lastSavedSignature) {
      refreshTodayArchive?.(currentTodoDate, todos, dailyNote);
      return;
    }

    if (!saveDirectory.trim()) return;
    if (!todos.length && !hasNoteContent(dailyNote, noteTemplate) && !lastSavedSignature) return;

    const timer = window.setTimeout(() => {
      autoSaveTimer.current = null;
      if (getTodoSignature(currentTodoDate, todos, dailyNote, markdownOptions) === loadLastSavedSignature()) {
        refreshTodayArchive?.(currentTodoDate, todos, dailyNote);
        return;
      }
      autoSaveRequestId.current += 1;
      const requestId = autoSaveRequestId.current;

      void saveTodosToDisk(currentTodoDate, todos, dailyNote)
        .catch((error) => {
          if (requestId === autoSaveRequestId.current) {
            console.error("Failed to auto-save todo markdown", error);
            setSaveState("error");
          }
        });
    }, 700);

    autoSaveTimer.current = timer;

    return () => {
      if (autoSaveTimer.current === timer) {
        window.clearTimeout(timer);
        autoSaveTimer.current = null;
      }
    };
  }, [currentTodoDate, dailyNote, enabled, markdownOptions, noteTemplate, refreshTodayArchive, saveDirectory, saveTodosToDisk, setSaveState, todos]);

  useEffect(
    () => () => {
      if (autoSaveTimer.current !== null) {
        window.clearTimeout(autoSaveTimer.current);
      }
    },
    [],
  );
}
