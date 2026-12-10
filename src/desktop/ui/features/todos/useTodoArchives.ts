import { useCallback, useEffect, useState } from "react";
import { mergeArchiveTodos, toArchiveSnapshotTodos } from "./archiveSnapshot.ts";
import { loadTodoArchives, normalizeTodo, saveTodoArchives } from "./storage.ts";
import { filterArchivesByRetention, type TodoArchiveRetentionDays } from "./todoPrefs.ts";
import type { TodoArchive, TodoItem } from "./types.ts";
import { useTodoFileField } from "./useTodoFileField.ts";

export type RefreshArchiveOptions = {
  createIfMissing?: boolean;
};

function archivedTodoSnapshot(todo: Partial<TodoItem>) {
  const normalized = normalizeTodo({
    ...todo,
    id: typeof todo.id === "string" && todo.id ? todo.id : "_",
    createdAt: typeof todo.createdAt === "number" ? todo.createdAt : 0,
    subtasks: Array.isArray(todo.subtasks)
      ? todo.subtasks.map((sub, index) => ({
          ...sub,
          id: typeof sub?.id === "string" && sub.id.trim() ? sub.id.trim() : `_${index}`,
        }))
      : undefined,
  });
  delete normalized.startedAt;
  delete normalized.focusedAt;
  return normalized;
}

function isSameArchiveContent(left: TodoArchive, right: TodoArchive): boolean {
  return (
    left.date === right.date &&
    left.dailyNote === right.dailyNote &&
    Boolean(left.savedToDisk) === Boolean(right.savedToDisk) &&
    (left.filePath ?? undefined) === (right.filePath ?? undefined) &&
    left.todos.length === right.todos.length &&
    JSON.stringify(left.todos.map(archivedTodoSnapshot)) ===
      JSON.stringify(right.todos.map(archivedTodoSnapshot))
  );
}

function mergeSyncedArchive(existing: TodoArchive | undefined, next: TodoArchive): TodoArchive {
  if (!existing || existing.savedToDisk) return next;
  const todos = mergeArchiveTodos(existing.todos, next.todos);
  return {
    ...next,
    todos,
    dailyNote: next.dailyNote.trim() ? next.dailyNote : existing.dailyNote,
  };
}

export function useTodoArchives(retentionDays: TodoArchiveRetentionDays = 0) {
  const [archives, setArchives] = useState<TodoArchive[]>(loadTodoArchives);
  useTodoFileField("archives", setArchives);

  const upsertArchive = useCallback(
    (
      date: string,
      todoList: TodoItem[],
      nextDailyNote: string,
      savedToDisk: boolean,
      filePath?: string,
    ) => {
      const archive: TodoArchive = {
        date,
        todos: toArchiveSnapshotTodos(todoList, date),
        dailyNote: nextDailyNote,
        savedAt: Date.now(),
        savedToDisk,
        filePath,
      };

      setArchives((currentArchives) => {
        const merged = mergeSyncedArchive(
          currentArchives.find((item) => item.date === date),
          archive,
        );
        const sorted = [merged, ...currentArchives.filter((item) => item.date !== date)].sort(
          (a, b) => b.date.localeCompare(a.date),
        );
        return filterArchivesByRetention(sorted, date, retentionDays);
      });
    },
    [retentionDays],
  );

  const refreshArchive = useCallback(
    (date: string, todoList: TodoItem[], nextDailyNote: string, options?: RefreshArchiveOptions) => {
      setArchives((currentArchives) => {
        const existing = currentArchives.find((item) => item.date === date);
        if (!existing && !options?.createIfMissing) return currentArchives;
        const merged = mergeSyncedArchive(existing, {
          date,
          todos: todoList,
          dailyNote: nextDailyNote,
          savedAt: Date.now(),
          savedToDisk: existing?.savedToDisk ?? false,
          filePath: existing?.filePath,
        });
        if (existing && isSameArchiveContent(existing, merged)) {
          const pruned = filterArchivesByRetention(currentArchives, date, retentionDays);
          return pruned.length === currentArchives.length ? currentArchives : pruned;
        }
        const sorted = [merged, ...currentArchives.filter((item) => item.date !== date)].sort(
          (a, b) => b.date.localeCompare(a.date),
        );
        return filterArchivesByRetention(sorted, date, retentionDays);
      });
    },
    [retentionDays],
  );

  useEffect(() => {
    saveTodoArchives(archives);
  }, [archives]);

  return { archives, setArchives, upsertArchive, refreshArchive };
}
