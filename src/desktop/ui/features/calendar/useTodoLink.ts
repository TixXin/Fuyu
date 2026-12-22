import { todosV1 } from "@fuyu/plugin-services";
import { useCallback, useEffect, useMemo, useState } from "react";
import { splitProjectPrefix } from "../../lib/todo-projects/prefix.ts";
import { windowServices } from "../plugin-kernel/services";
import { followTodoDay, type TodoDay } from "./todoDay.ts";

export type TodoLink = TodoDay & { onAdd: (title: string, date: string) => void };

const todos = windowServices.get(todosV1);

export function useTodoLink(enabled: boolean): TodoLink | null {
  const [day, setDay] = useState<TodoDay | null>(null);
  useEffect(() => {
    if (!enabled) return;
    return followTodoDay(
      {
        list: () => todos.list({}),
        onChanged: (listener) => todos.on("changed", listener),
        onServices: (listener) => windowServices.watch(listener),
        ready: () => windowServices.has(todosV1.name),
      },
      setDay,
    );
  }, [enabled]);
  const onAdd = useCallback((text: string, date: string) => {
    const { title, project } = splitProjectPrefix(text);
    if (!title) return;
    todos.add({ title, date, ...(project ? { project } : {}) }).catch((error: unknown) => {
      console.error("Failed to add a todo from the calendar", error);
    });
  }, []);
  return useMemo(() => (enabled && day ? { ...day, onAdd } : null), [enabled, day, onAdd]);
}
