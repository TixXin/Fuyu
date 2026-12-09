import { useCallback, useEffect, useState, type Dispatch, type SetStateAction } from "react";
import { remindersV1 } from "@fuyu/plugin-services";
import { useTranslation } from "../../i18n";
import { windowServices } from "../plugin-kernel/services";
import { retagScheduledTodo } from "./anchorMove.ts";
import { DUE_REMINDER_SOURCE, dueReminderId, pickDueReminders } from "./dueReminders.ts";
import { sharedTodoReminderSeen } from "./reminderSeenStore.ts";
import { normalizeExternalRef, normalizeOptionalToken, normalizeTimeOfDay, normalizeTodoNote, sortScheduledTodos, splitDueTodos, toTodoItems } from "./schedule.ts";
import { createTodoId, loadScheduledTodos, saveScheduledTodos } from "./storage.ts";
import { readTags, type TodoTags } from "./tags.ts";
import { getLogicalTodoDate, type TodoDueReminderScope } from "./todoPrefs.ts";
import type { ScheduledTodo, TodoItem } from "./types.ts";
import { useTodoFileField } from "./useTodoFileField";

export function useScheduledTodos(
  currentTodoDate: string,
  setTodos: Dispatch<SetStateAction<TodoItem[]>>,
  dayStartHour = 0,
  dueReminderScope: TodoDueReminderScope = "high",
) {
  const { dueTitle, dueTitleAny } = useTranslation().todoIsland.tags;
  const [scheduledTodos, setScheduledTodos] = useState<ScheduledTodo[]>(loadScheduledTodos);
  useTodoFileField("scheduled", setScheduledTodos);

  useEffect(() => {
    saveScheduledTodos(scheduledTodos);
  }, [scheduledTodos]);

  const notifyDueTodos = useCallback(
    (due: readonly ScheduledTodo[]) => {
      sharedTodoReminderSeen.prune(currentTodoDate);
      const seen = sharedTodoReminderSeen.forDate(currentTodoDate);
      for (const todo of pickDueReminders(due, seen, dueReminderScope)) {
        const title = todo.priority === "high" ? dueTitle : dueTitleAny;
        void windowServices.get(remindersV1).push({ id: dueReminderId(todo), source: DUE_REMINDER_SOURCE, icon: "flag", title, detail: todo.title }).catch(() => undefined);
      }
    },
    [currentTodoDate, dueReminderScope, dueTitle, dueTitleAny],
  );

  useEffect(() => {
    if (currentTodoDate !== getLogicalTodoDate(new Date(), dayStartHour)) {
      return;
    }

    const { due, later } = splitDueTodos(scheduledTodos, currentTodoDate);
    if (due.length === 0) return;

    setScheduledTodos(later);
    setTodos((currentTodos) => [
      ...toTodoItems(due).filter((todo) => !currentTodos.some((item) => item.id === todo.id)),
      ...currentTodos,
    ]);
    notifyDueTodos(due);
  }, [currentTodoDate, dayStartHour, notifyDueTodos, scheduledTodos, setTodos]);

  const scheduleTodo = useCallback(
    (
      title: string,
      date: string,
      project?: string,
      tags?: TodoTags,
      extra?: { note?: string; createdAt?: number; seriesId?: string; timeOfDay?: string; source?: string; externalId?: string },
    ): ScheduledTodo => {
      const createdAt = typeof extra?.createdAt === "number" && Number.isFinite(extra.createdAt) ? extra.createdAt : Date.now();
      const seriesId = normalizeOptionalToken(extra?.seriesId);
      const todo: ScheduledTodo = {
        id: createTodoId(),
        title,
        date,
        createdAt,
        ...(project ? { project } : {}),
        ...(tags ? readTags(tags) : {}),
        ...normalizeTodoNote(extra?.note),
        ...(seriesId ? { seriesId } : {}),
        ...normalizeTimeOfDay(extra?.timeOfDay),
        ...normalizeExternalRef(extra?.source, extra?.externalId),
      };
      setScheduledTodos((current) => sortScheduledTodos([...current, todo]));
      return todo;
    },
    [],
  );

  const deleteScheduledTodo = useCallback((id: string) => {
    setScheduledTodos((current) => current.filter((todo) => todo.id !== id));
  }, []);

  const tagScheduledTodo = useCallback((id: string, tags: TodoTags) => {
    setScheduledTodos((current) => sortScheduledTodos(current.map((todo) => (todo.id === id ? retagScheduledTodo(todo, tags) : todo))));
  }, []);

  return { scheduledTodos, setScheduledTodos, scheduleTodo, deleteScheduledTodo, tagScheduledTodo, notifyDueTodos };
}
