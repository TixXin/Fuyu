import { useCallback, useEffect, useState } from "react";
import { mergeArchiveTodos, toArchiveSnapshotTodos } from "./archiveSnapshot.ts";
import { loadTodoArchives, saveTodoArchives } from "./storage.ts";
import { filterArchivesByRetention, type TodoArchiveRetentionDays } from "./todoPrefs.ts";
import type { TodoArchive, TodoItem } from "./types.ts";
import { useTodoFileField } from "./useTodoFileField.ts";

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

  useEffect(() => {
    saveTodoArchives(archives);
  }, [archives]);

  return { archives, setArchives, upsertArchive };
}
