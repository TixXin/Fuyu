import { MAX_TODO_PROJECTS, readProject, sortTodoProjects } from "./project.ts";
import type { TodoProject } from "./types";

export const TODO_PROJECT_EDIT_STORAGE_KEY = "fuyu-todo-project-edit";

const EDIT_MAX_AGE_MS = 5_000;

export type TodoProjectEdit =
  | { type: "add"; name: string }
  | { type: "rename"; id: string; name: string }
  | { type: "move"; id: string; by: -1 | 1 }
  | { type: "togglePin"; id: string }
  | { type: "reorder"; sourceName: string; targetName: string }
  | { type: "remove"; id: string };

export type AppliedProjectEdit = {
  projects: TodoProject[];
  renamed?: { from: string; to: string };
  removed?: string;
};

export function applyProjectEdit(projects: readonly TodoProject[], edit: TodoProjectEdit, newId: () => string): AppliedProjectEdit | null {
  if (edit.type === "add") {
    const name = readProject(edit.name);
    if (!name || projects.length >= MAX_TODO_PROJECTS || projects.some((project) => project.name === name)) return null;
    return { projects: sortTodoProjects([...projects, { id: newId(), name }]) };
  }
  if (edit.type === "reorder") {
    if (edit.sourceName === edit.targetName) return null;
    const ordered = sortTodoProjects(projects);
    const sourceIndex = ordered.findIndex((project) => project.name === edit.sourceName);
    const targetIndex = ordered.findIndex((project) => project.name === edit.targetName);
    if (sourceIndex < 0 || targetIndex < 0 || sourceIndex === targetIndex) return null;
    const targetPinned = Boolean(ordered[targetIndex].pinned);
    const next = [...ordered];
    const [moved] = next.splice(sourceIndex, 1);
    const updated: TodoProject = targetPinned ? { id: moved.id, name: moved.name, pinned: true } : { id: moved.id, name: moved.name };
    next.splice(targetIndex, 0, updated);
    return { projects: sortTodoProjects(next) };
  }
  const index = projects.findIndex((project) => project.id === edit.id);
  if (index < 0) return null;
  const project = projects[index];
  if (edit.type === "remove") {
    return { projects: projects.filter((item) => item.id !== edit.id), removed: project.name };
  }
  if (edit.type === "togglePin") {
    const nextPinned = !project.pinned;
    const updated: TodoProject = nextPinned ? { id: project.id, name: project.name, pinned: true } : { id: project.id, name: project.name };
    const others = projects.filter((item) => item.id !== edit.id);
    const next = nextPinned ? [updated, ...others] : [...others.filter((item) => item.pinned), updated, ...others.filter((item) => !item.pinned)];
    return { projects: sortTodoProjects(next) };
  }
  if (edit.type === "move") {
    const ordered = sortTodoProjects(projects);
    const orderedIndex = ordered.findIndex((item) => item.id === edit.id);
    const to = orderedIndex + edit.by;
    if (orderedIndex < 0 || to < 0 || to >= ordered.length) return null;
    if (Boolean(ordered[orderedIndex].pinned) !== Boolean(ordered[to].pinned)) return null;
    const next = [...ordered];
    [next[orderedIndex], next[to]] = [next[to], next[orderedIndex]];
    return { projects: next };
  }
  const name = readProject(edit.name);
  if (!name || name === project.name || projects.some((item) => item.name === name)) return null;
  return {
    projects: projects.map((item) => (item.id === edit.id ? { ...item, name } : item)),
    renamed: { from: project.name, to: name },
  };
}

export function requestTodoProjectEdit(edit: TodoProjectEdit) {
  try {
    localStorage.setItem(TODO_PROJECT_EDIT_STORAGE_KEY, JSON.stringify({ edit, requestedAt: Date.now(), nonce: Math.random() }));
  } catch (error) {
    console.error("Failed to send the project edit to the island", error);
  }
}

export function readTodoProjectEdit(value: string | null, now = Date.now()): TodoProjectEdit | null {
  if (!value) return null;
  try {
    const parsed = JSON.parse(value) as { edit?: TodoProjectEdit; requestedAt?: unknown };
    if (typeof parsed.requestedAt !== "number" || now - parsed.requestedAt > EDIT_MAX_AGE_MS) return null;
    const edit = parsed.edit;
    if (!edit || typeof edit !== "object") return null;
    if (edit.type === "add" && typeof edit.name === "string") return edit;
    if (edit.type === "rename" && typeof edit.id === "string" && typeof edit.name === "string") return edit;
    if (edit.type === "move" && typeof edit.id === "string" && (edit.by === -1 || edit.by === 1)) return edit;
    if (edit.type === "togglePin" && typeof edit.id === "string") return edit;
    if (edit.type === "reorder" && typeof edit.sourceName === "string" && typeof edit.targetName === "string") return edit;
    if (edit.type === "remove" && typeof edit.id === "string") return edit;
    return null;
  } catch {
    return null;
  }
}
