import { useCallback, useEffect, useRef } from "react";
import { visibilityInterval } from "../../lib/useVisibilityInterval";
import { withoutStart } from "./activeTodos.ts";
import type { TodosData } from "./api";
import { originTodoId } from "./archiveSnapshot.ts";
import { nextCarriedFrom } from "./deadline.ts";
import { getTodoSignature, type TodoMarkdownOptions } from "./markdown.ts";
import { hasNoteContent } from "./newTodoDefaults.ts";
import { withoutFocus } from "./normalize.ts";
import { isDateString } from "./schedule.ts";
import { clearLastSavedSignature, loadLastSavedSignature, saveLastSavedSignature } from "./storage.ts";
import { getLogicalTodoDate } from "./todoPrefs.ts";
import { adoptTodoFileData, canRolloverTodoFile, flushTodoChanges, rolloverTodoFile } from "./todoStore.ts";
import type { RefreshArchiveOptions } from "./useTodoArchives.ts";
import type { ScheduledTodo, TodoItem } from "./types.ts";

const ROLLOVER_FIELDS: readonly (keyof TodosData)[] = [
  "date",
  "todos",
  "scheduled",
  "archives",
  "dailyNote",
  "activeTodoId",
];

type TodoRolloverOptions = {
  currentTodoDate: string;
  dayStartHour?: number;
  archiveRetentionDays?: number;
  markdownOptions?: TodoMarkdownOptions;
  noteTemplate?: string;
  todos: TodoItem[];
  dailyNote: string;
  carryOverIncompleteTodos: boolean;
  saveDirectory: string;
  planLeftBehindScheduled: () => ScheduledTodo[];
  saveTodosToDisk: (date: string, todoList: TodoItem[], nextDailyNote: string) => Promise<unknown>;
  upsertArchive: (date: string, todoList: TodoItem[], nextDailyNote: string, savedToDisk: boolean) => void;
  refreshArchive?: (date: string, todoList: TodoItem[], nextDailyNote: string, options?: RefreshArchiveOptions) => void;
  onStartDay: (nextDate: string, carriedTodos: TodoItem[]) => void;
  onAtomicRollover: (promotedDue: ScheduledTodo[]) => void;
};

export function useTodoRollover({
  currentTodoDate,
  dayStartHour = 0,
  archiveRetentionDays = 0,
  markdownOptions,
  noteTemplate = "",
  todos,
  dailyNote,
  carryOverIncompleteTodos,
  saveDirectory,
  planLeftBehindScheduled,
  saveTodosToDisk,
  upsertArchive,
  refreshArchive,
  onStartDay,
  onAtomicRollover,
}: TodoRolloverOptions) {
  const checkedDayStart = useRef<number | null>(null);
  const rollingRef = useRef(false);

  const rolloverToToday = useCallback(
    async (nextDate: string) => {
      if (rollingRef.current) return;
      rollingRef.current = true;
      try {
        if (canRolloverTodoFile()) {
          await flushTodoChanges();
          const leftBehindScheduled = carryOverIncompleteTodos ? [] : planLeftBehindScheduled();
          const result = await rolloverTodoFile({
            expectedDate: currentTodoDate,
            targetDate: nextDate,
            carryOverIncomplete: carryOverIncompleteTodos,
            noteTemplate,
            archiveRetentionDays,
            leftBehindScheduled,
          });
          if (!result) return;
          adoptTodoFileData(result.data, result.revision, ROLLOVER_FIELDS);
          if (!result.rolledOver) return;

          onAtomicRollover(result.promotedDue);

          if (result.archivedDate && saveDirectory.trim()) {
            const archivedSignature = getTodoSignature(
              result.archivedDate,
              result.archivedTodos,
              result.archivedDailyNote,
              markdownOptions,
            );
            if (archivedSignature !== loadLastSavedSignature()) {
              try {
                await saveTodosToDisk(result.archivedDate, result.archivedTodos, result.archivedDailyNote);
              } catch (error) {
                console.error("Failed to auto-save todo markdown", error);
              }
            }
          }

          if (result.data.todos.length > 0) {
            clearLastSavedSignature();
          } else {
            saveLastSavedSignature(getTodoSignature(nextDate, [], noteTemplate, markdownOptions));
          }
          return;
        }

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
      archiveRetentionDays,
      carryOverIncompleteTodos,
      currentTodoDate,
      dailyNote,
      markdownOptions,
      noteTemplate,
      onAtomicRollover,
      onStartDay,
      planLeftBehindScheduled,
      refreshArchive,
      saveDirectory,
      saveTodosToDisk,
      todos,
      upsertArchive,
    ],
  );

  useEffect(() => {
    if (checkedDayStart.current === dayStartHour) return;
    checkedDayStart.current = dayStartHour;
    const today = getLogicalTodoDate(new Date(), dayStartHour);
    if (!isDateString(currentTodoDate) || currentTodoDate < today) {
      void rolloverToToday(today);
    }
  }, [currentTodoDate, dayStartHour, rolloverToToday]);

  useEffect(() => {
    const checkForNewDay = () => {
      const today = getLogicalTodoDate(new Date(), dayStartHour);
      if (!isDateString(currentTodoDate) || currentTodoDate < today) {
        void rolloverToToday(today);
      }
    };
    return visibilityInterval(checkForNewDay, 30_000);
  }, [currentTodoDate, dayStartHour, rolloverToToday]);
}
