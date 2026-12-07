import { parseTodoInlineSyntax } from "./inlineSyntax.ts";
import type { TodoTags } from "./tags.ts";
import type { TodoDefaultPriority } from "./todoPrefs.ts";
import type { TodoPriority, TodoProject, TodoRecurrence } from "./types.ts";

const INBOX = "";

type PlannedBase = {
  title: string;
  project?: string;
  note?: string;
  createdAt?: number;
  clearDraftTodo: true;
  clearDraftDate: true;
};

export type PlannedTodoAddition =
  | (PlannedBase & { kind: "schedule"; date: string; tags?: TodoTags })
  | (PlannedBase & { kind: "today"; priority?: TodoPriority; recurrence?: TodoRecurrence });

export function defaultProjectName(projectId: string, projects: readonly TodoProject[]): string | undefined {
  if (!projectId) return undefined;
  return projects.find((project) => project.id === projectId)?.name;
}

export function newTodoPriority(written: TodoPriority | undefined, fallback: TodoDefaultPriority): TodoPriority | undefined {
  return written ?? (fallback === "none" ? undefined : fallback);
}

export function composerTarget({ picked, filter, defaultProject, projects }: {
  picked: string | null;
  filter: string | null;
  defaultProject?: string;
  projects: readonly string[];
}): string {
  const wanted = picked ?? filter ?? defaultProject ?? INBOX;
  return wanted === INBOX || projects.includes(wanted) ? wanted : INBOX;
}

export function hasNoteContent(note: string, template: string): boolean {
  const text = note.trim();
  return text !== "" && text !== template.trim();
}

export function planNewTodoAddition(input: {
  rawTitle: string;
  defaultProject?: string;
  targetDateInput: string | null | undefined;
  currentTodoDate: string;
  inlineSyntax: boolean;
  defaultPriority: TodoDefaultPriority;
  note?: string;
  createdAt?: number;
}): PlannedTodoAddition | null {
  const parsed = parseTodoInlineSyntax(input.rawTitle, input.currentTodoDate, input.inlineSyntax);
  if (!parsed.title) return null;
  const project = parsed.project ?? input.defaultProject;
  const targetDate = parsed.date ?? input.targetDateInput ?? null;
  const priority = newTodoPriority(parsed.priority, input.defaultPriority);
  const cleanNote = input.note?.trim() || undefined;
  const base: PlannedBase = {
    title: parsed.title,
    ...(project ? { project } : {}),
    ...(cleanNote ? { note: cleanNote } : {}),
    ...(input.createdAt !== undefined ? { createdAt: input.createdAt } : {}),
    clearDraftTodo: true,
    clearDraftDate: true,
  };
  if (targetDate && targetDate > input.currentTodoDate) {
    const tags: TodoTags | undefined = priority || parsed.recurrence
      ? { ...(priority ? { priority } : {}), ...(parsed.recurrence ? { recurrence: parsed.recurrence } : {}) }
      : undefined;
    return { kind: "schedule", date: targetDate, ...base, ...(tags ? { tags } : {}) };
  }
  return {
    kind: "today",
    ...base,
    ...(priority ? { priority } : {}),
    ...(parsed.recurrence ? { recurrence: parsed.recurrence } : {}),
  };
}
