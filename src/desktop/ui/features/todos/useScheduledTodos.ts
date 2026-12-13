import { useCallback, useEffect, useState, type Dispatch, type SetStateAction } from "react";
import { retagScheduledTodo } from "./anchorMove.ts";
import {
  normalizeExternalRef,
  normalizeOptionalToken,
  normalizeTimeOfDay,
  normalizeTodoNote,
  sortScheduledTodos,
  splitDueTodos,
  toTodoItems,
} from "./schedule.ts";
import { createTodoId, loadScheduledTodos, saveScheduledTodos } from "./storage.ts";
import { readTags, type TodoTags } from "./tags.ts";
import { getLogicalTodoDate } from "./todoPrefs.ts";
import { canRolloverTodoFile } from "./todoStore.ts";
import type { ScheduledTodo, TodoItem } from "./types.ts";
import { useTodoFileField } from "./useTodoFileField";

export function useScheduledTodos(
  currentTodoDate: string,
  setTodos: Dispatch<SetStateAction<TodoItem[]>>,
  dayStartHour = 0,
) {
  const [scheduledTodos, setScheduledTodos] = useState<ScheduledTodo[]>(loadScheduledTodos);
  useTodoFileField("scheduled", setScheduledTodos);

  useEffect(() => {
    saveScheduledTodos(scheduledTodos);
  }, [scheduledTodos]);

  useEffect(() => {
    if (canRolloverTodoFile() || currentTodoDate !== getLogicalTodoDate(new Date(), dayStartHour)) {
      return;
    }
    const { due, later } = splitDueTodos(scheduledTodos, currentTodoDate);
    if (due.length === 0) return;

    setScheduledTodos(later);
    setTodos((currentTodos) => [
      ...toTodoItems(due).filter((todo) => !currentTodos.some((item) => item.id === todo.id)),
      ...currentTodos,
    ]);
  }, [currentTodoDate, dayStartHour, scheduledTodos, setTodos]);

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

  return { scheduledTodos, setScheduledTodos, scheduleTodo, deleteScheduledTodo, tagScheduledTodo };
}
