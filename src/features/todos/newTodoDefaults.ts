import { parseTodoInlineSyntax } from "./inlineSyntax.ts";
import type { TodoTags } from "./tags.ts";
import type { TodoDefaultPriority } from "./todoPrefs.ts";
import type { TodoPriority, TodoProject, TodoRecurrence } from "./types.ts";

const INBOX = "";

export type PlannedTodoAddition =
  | {
      kind: "schedule";
      title: string;
      date: string;
      project?: string;
      tags?: TodoTags;
      note?: string;
      createdAt?: number;
      clearDraftTodo: true;
      clearDraftDate: true;
    }
  | {
      kind: "today";
      title: string;
      project?: string;
      priority?: TodoPriority;
      recurrence?: TodoRecurrence;
      note?: string;
      createdAt?: number;
      clearDraftTodo: true;
      clearDraftDate: true;
    };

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

export function planNewTodoAddition({
  rawTitle,
  defaultProject,
  targetDateInput,
  currentTodoDate,
  inlineSyntax,
  defaultPriority,
  note,
  createdAt,
}: {
  rawTitle: string;
  defaultProject?: string;
  targetDateInput: string | null | undefined;
  currentTodoDate: string;
  inlineSyntax: boolean;
  defaultPriority: TodoDefaultPriority;
  note?: string;
  createdAt?: number;
}): PlannedTodoAddition | null {
  const parsed = parseTodoInlineSyntax(rawTitle, currentTodoDate, inlineSyntax);
  if (!parsed.title) return null;
  const project = parsed.project ?? defaultProject;
  const targetDate = parsed.date ?? targetDateInput ?? null;
  const priority = newTodoPriority(parsed.priority, defaultPriority);
  const cleanNote = note?.trim() || undefined;
  if (targetDate && targetDate > currentTodoDate) {
    const tags: TodoTags | undefined = priority || parsed.recurrence
      ? { ...(priority ? { priority } : {}), ...(parsed.recurrence ? { recurrence: parsed.recurrence } : {}) }
      : undefined;
    return {
      kind: "schedule",
      title: parsed.title,
      date: targetDate,
      ...(project ? { project } : {}),
      ...(tags ? { tags } : {}),
      ...(cleanNote ? { note: cleanNote } : {}),
      ...(createdAt !== undefined ? { createdAt } : {}),
      clearDraftTodo: true,
      clearDraftDate: true,
    };
  }
  return {
    kind: "today",
    title: parsed.title,
    ...(project ? { project } : {}),
    ...(priority ? { priority } : {}),
    ...(parsed.recurrence ? { recurrence: parsed.recurrence } : {}),
    ...(cleanNote ? { note: cleanNote } : {}),
    ...(createdAt !== undefined ? { createdAt } : {}),
    clearDraftTodo: true,
    clearDraftDate: true,
  };
}
