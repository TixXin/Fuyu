import type { TodoItem } from "./types";

export function originTodoId(todo: Pick<TodoItem, "id" | "entityId">): string {
  const entityId = typeof todo.entityId === "string" ? todo.entityId.trim() : "";
  return entityId || todo.id;
}

export function archiveSnapshotId(originId: string, date: string): string {
  const suffix = `@${date}`;
  return originId.endsWith(suffix) ? originId : `${originId}${suffix}`;
}

export function toArchiveSnapshotTodo(todo: TodoItem, date: string): TodoItem {
  const origin = originTodoId(todo);
  const next: TodoItem = {
    ...todo,
    id: archiveSnapshotId(origin, date),
    entityId: origin,
  };
  delete next.updatedAt;
  delete next.deviceId;
  return next;
}

export function toArchiveSnapshotTodos(todos: readonly TodoItem[], date: string): TodoItem[] {
  return todos.map((todo) => toArchiveSnapshotTodo(todo, date));
}

export function mergeArchiveTodos(existing: readonly TodoItem[], incoming: readonly TodoItem[]): TodoItem[] {
  const seen = new Set(existing.map((todo) => originTodoId(todo)));
  return [...existing, ...incoming.filter((todo) => {
    const key = originTodoId(todo);
    if (seen.has(key)) return false;
    seen.add(key);
    return true;
  })];
}
