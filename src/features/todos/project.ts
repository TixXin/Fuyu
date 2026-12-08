import { readProject } from "../../lib/todo-projects/prefix.ts";
import type { TodoItem } from "./types";

export { MAX_TODO_PROJECTS, normalizeTodoProjects, readProject, sortTodoProjects, splitProjectPrefix } from "../../lib/todo-projects/prefix.ts";

export function projectsOf(todos: readonly Pick<TodoItem, "project">[]): string[] {
  return [...new Set(todos.flatMap((todo) => (todo.project ? [todo.project] : [])))];
}

export function groupByProject<T extends Pick<TodoItem, "project">>(todos: readonly T[], order: readonly string[] = []): { project: string | null; todos: T[] }[] {
  const present = new Set(projectsOf(todos));
  const groups = [...new Set([...order.filter((name) => present.has(name)), ...present])].map((project) => ({ project: project as string | null, todos: todos.filter((todo) => todo.project === project) }));
  const rest = todos.filter((todo) => !todo.project);
  return rest.length > 0 ? [...groups, { project: null, todos: rest }] : groups;
}

export function mapProjects<T extends { project?: string }>(items: T[], to: (name: string) => string | undefined): T[] {
  let changed = false;
  const next = items.map((item) => {
    if (!item.project) return item;
    const project = to(item.project);
    if (project === item.project) return item;
    changed = true;
    const { project: _old, ...rest } = item;
    return (project ? { ...rest, project } : rest) as T;
  });
  return changed ? next : items;
}

function withTodoProject<T extends { project?: string }>(item: T, project: string | undefined): T {
  const nextProject = project ? readProject(project) : undefined;
  if (item.project === nextProject) return item;
  const { project: _old, ...rest } = item;
  return (nextProject ? { ...rest, project: nextProject } : rest) as T;
}

export function reorderTodoItem<T extends { id: string; project?: string }>(todos: readonly T[], sourceId: string, targetId: string): T[] {
  if (sourceId === targetId) return [...todos];
  const sourceIndex = todos.findIndex((todo) => todo.id === sourceId);
  const targetIndex = todos.findIndex((todo) => todo.id === targetId);
  if (sourceIndex < 0 || targetIndex < 0 || sourceIndex === targetIndex) return [...todos];
  const targetProject = todos[targetIndex].project;
  const nextTodos = [...todos];
  const [moved] = nextTodos.splice(sourceIndex, 1);
  nextTodos.splice(targetIndex, 0, withTodoProject(moved, targetProject));
  return nextTodos;
}

export function moveTodoToProject<T extends { id: string; project?: string }>(todos: readonly T[], todoId: string, project: string | undefined): T[] {
  const index = todos.findIndex((todo) => todo.id === todoId);
  if (index < 0) return [...todos];
  const updated = withTodoProject(todos[index], project);
  if (updated === todos[index]) return [...todos];
  return todos.map((todo, i) => (i === index ? updated : todo));
}
