import { useCallback, useEffect, useRef } from "react";
import { visibilityInterval } from "../../lib/useVisibilityInterval";
import { withoutStart } from "./activeTodos.ts";
import { originTodoId } from "./archiveSnapshot.ts";
import { nextCarriedFrom } from "./deadline.ts";
import { getTodoSignature, type TodoMarkdownOptions } from "./markdown.ts";
import { hasNoteContent } from "./newTodoDefaults.ts";
import { withoutFocus } from "./normalize.ts";
import { isDateString } from "./schedule.ts";
import { clearLastSavedSignature, loadLastSavedSignature, saveLastSavedSignature } from "./storage.ts";
import { getLogicalTodoDate } from "./todoPrefs.ts";
import { canRolloverTodoFile } from "./todoStore.ts";
import type { TodoItem } from "./types.ts";
import type { RefreshArchiveOptions } from "./useTodoArchives.ts";

type TodoRolloverOptions = {
  enabled?: boolean;
  currentTodoDate: string;
  dayStartHour?: number;
  markdownOptions?: TodoMarkdownOptions;
  noteTemplate?: string;
  todos: TodoItem[];
  dailyNote: string;
  carryOverIncompleteTodos: boolean;
  saveDirectory: string;
  saveTodosToDisk: (date: string, todoList: TodoItem[], nextDailyNote: string) => Promise<unknown>;
  upsertArchive: (date: string, todoList: TodoItem[], nextDailyNote: string, savedToDisk: boolean) => void;
  refreshArchive?: (date: string, todoList: TodoItem[], nextDailyNote: string, options?: RefreshArchiveOptions) => void;
  onStartDay: (nextDate: string, carriedTodos: TodoItem[]) => void;
};

export function useTodoRollover({
  enabled = true,
  currentTodoDate,
  dayStartHour = 0,
  markdownOptions,
  noteTemplate = "",
  todos,
  dailyNote,
  carryOverIncompleteTodos,
  saveDirectory,
  saveTodosToDisk,
  upsertArchive,
  refreshArchive,
  onStartDay,
}: TodoRolloverOptions) {
  const checkedDayStart = useRef<number | null>(null);
  const rollingRef = useRef(false);

  const rolloverToToday = useCallback(
    async (nextDate: string) => {
      if (!enabled || canRolloverTodoFile() || rollingRef.current) return;
      rollingRef.current = true;
      try {
        const signature = getTodoSignature(currentTodoDate, todos, dailyNote, markdownOptions);
        const lastSavedSignature = loadLastSavedSignature();
        const carriedTodos = carryOverIncompleteTodos
          ? todos
              .filter((todo) => !todo.completed)
              .map((todo) => {
                const carriedFrom = nextCarriedFrom(todo, currentTodoDate);
                const cleaned = withoutStart(withoutFocus(todo));
                const next: TodoItem = {
                  ...cleaned,
                  id: originTodoId(todo),
                  completed: false,
                  ...(carriedFrom ? { carriedFrom } : {}),
                };
                delete next.entityId;
                return next;
              })
          : [];

        if (todos.length > 0 || hasNoteContent(dailyNote, noteTemplate)) {
          if (signature !== lastSavedSignature) {
            if (saveDirectory.trim()) {
              try {
                await saveTodosToDisk(currentTodoDate, todos, dailyNote);
              } catch (error) {
                console.error("Failed to auto-save todo markdown", error);
                upsertArchive(currentTodoDate, todos, dailyNote, false);
              }
            } else {
              upsertArchive(currentTodoDate, todos, dailyNote, false);
            }
          } else if (refreshArchive) {
            refreshArchive(currentTodoDate, todos, dailyNote, { createIfMissing: true });
          } else {
            upsertArchive(currentTodoDate, todos, dailyNote, false);
          }
        }

        onStartDay(nextDate, carriedTodos);

        if (carriedTodos.length > 0) {
          clearLastSavedSignature();
        } else {
          saveLastSavedSignature(getTodoSignature(nextDate, [], noteTemplate, markdownOptions));
        }
      } finally {
        rollingRef.current = false;
      }
    },
    [
      carryOverIncompleteTodos,
      currentTodoDate,
      dailyNote,
      enabled,
      markdownOptions,
      noteTemplate,
      onStartDay,
      refreshArchive,
      saveDirectory,
      saveTodosToDisk,
      todos,
      upsertArchive,
    ],
  );

  useEffect(() => {
    if (!enabled || canRolloverTodoFile()) return;
    if (checkedDayStart.current === dayStartHour) return;
    checkedDayStart.current = dayStartHour;
    const today = getLogicalTodoDate(new Date(), dayStartHour);
    if (!isDateString(currentTodoDate) || currentTodoDate < today) {
      void rolloverToToday(today);
    }
  }, [currentTodoDate, dayStartHour, enabled, rolloverToToday]);

  useEffect(() => {
    if (!enabled || canRolloverTodoFile()) return;
    const checkForNewDay = () => {
      const today = getLogicalTodoDate(new Date(), dayStartHour);
      if (!isDateString(currentTodoDate) || currentTodoDate < today) {
        void rolloverToToday(today);
      }
    };
    return visibilityInterval(checkForNewDay, 30_000);
  }, [currentTodoDate, dayStartHour, enabled, rolloverToToday]);
}
