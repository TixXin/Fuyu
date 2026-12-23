import type { TodoItem, TodoSubtask } from "./types";

export function isInProgress(todo: TodoItem) {
  return !todo.completed && typeof todo.startedAt === "number";
}

export function activeSubtaskOf(todo: TodoItem): TodoSubtask | null {
  if (!isInProgress(todo) || !todo.activeSubtaskId) return null;
  return todo.subtasks?.find((subtask) => subtask.id === todo.activeSubtaskId && !subtask.completed) ?? null;
}

export function activeTodoTitle(todo: TodoItem): string {
  return activeSubtaskOf(todo)?.title ?? todo.title;
}

export function latestStartedId(todos: readonly TodoItem[]) {
  let latest: TodoItem | null = null;
  for (const todo of todos) {
    if (isInProgress(todo) && (latest === null || (todo.startedAt ?? 0) > (latest.startedAt ?? 0))) latest = todo;
  }
  return latest?.id ?? null;
}

export function withoutStart<T extends Pick<TodoItem, "startedAt" | "activeSubtaskId">>(todo: T): T {
  if (todo.startedAt === undefined && todo.activeSubtaskId === undefined) return todo;
  const next = { ...todo };
  delete next.startedAt;
  delete next.activeSubtaskId;
  return next;
}

export function toggleStarted(todos: TodoItem[], id: string, now: number) {
  return todos.map((todo) => {
    if (todo.id !== id || todo.completed) return todo;
    return isInProgress(todo) ? withoutStart(todo) : { ...todo, startedAt: now };
  });
}

export function toggleSubtaskStarted(todos: TodoItem[], todoId: string, subtaskId: string, now: number) {
  return todos.map((todo) => {
    if (todo.id !== todoId || todo.completed) return todo;
    const subtask = todo.subtasks?.find((item) => item.id === subtaskId);
    if (!subtask || subtask.completed) return todo;
    if (isInProgress(todo) && todo.activeSubtaskId === subtaskId) return withoutStart(todo);
    return { ...todo, startedAt: now, activeSubtaskId: subtaskId };
  });
}

export function adoptActiveTodo(todos: TodoItem[], activeTodoId: string | null, now: number) {
  if (!activeTodoId) return todos;
  const target = todos.find((todo) => todo.id === activeTodoId);
  if (!target || target.completed || isInProgress(target)) return todos;
  const latest = todos.reduce((max, todo) => (isInProgress(todo) ? Math.max(max, todo.startedAt ?? 0) : max), 0);
  return todos.map((todo) => (todo.id === activeTodoId ? { ...todo, startedAt: Math.max(now, latest + 1) } : todo));
}
