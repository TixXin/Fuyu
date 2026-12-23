import { updateTodoNote } from "./normalize.ts";
import { composeTodoNote, noteImagePaths, stripNoteImages } from "./noteImages.ts";
import type { TodoItem } from "./types";

type Edited = Pick<TodoItem, "title" | "note">;
export type TodoEdit<T extends Edited = TodoItem> = { todo: T; lost: string; images: string[] };
export type TodoEditLoss = { kind: "noteFull" | "todoGone"; title: string; lost: string; images?: readonly string[] };

const JOINER = " · ";
const textOf = (note: string) => composeTodoNote(stripNoteImages(note), []);
const holds = (text: string, part: string) => `${JOINER}${text}${JOINER}`.includes(`${JOINER}${part}${JOINER}`);
const imageLabelOf = (note: string) => /!\[([^\]\n]*)\]\(</.exec(note)?.[1];

function mergeText(from: string, mine: string, latest: string): string {
  if (mine === from || mine === latest) return latest;
  if (latest === from || !latest || holds(mine, latest)) return mine;
  if (!mine || latest.startsWith(`${mine}${JOINER}`)) return latest;
  return `${mine}${JOINER}${latest}`;
}

function mergeImages(from: readonly string[], mine: readonly string[], latest: readonly string[]): string[] {
  return [
    ...latest.filter((path) => mine.includes(path) || !from.includes(path)),
    ...mine.filter((path) => !latest.includes(path) && !from.includes(path)),
  ];
}

function leftOut(text: string, note: string): string {
  const kept = stripNoteImages(note);
  if (kept === text) return "";
  const head = kept.endsWith("…") ? kept.slice(0, -1) : kept;
  return (text.startsWith(head) ? text.slice(head.length) : text).replace(/^[\s·]+/, "");
}

type Merged = { note: string; lost: string; images: string[] };

function mergeNote(from: string, mine: string, latest: string): Merged {
  const text = mergeText(textOf(from), textOf(mine), textOf(latest));
  const latestImages = noteImagePaths(latest);
  const images = mergeImages(noteImagePaths(from), noteImagePaths(mine), latestImages);
  if (text === textOf(latest) && images.join("\n") === latestImages.join("\n")) return { note: latest, lost: "", images: [] };
  const note = composeTodoNote(text, images, imageLabelOf(mine) ?? imageLabelOf(latest));
  const kept = noteImagePaths(note);
  return { note, lost: leftOut(text, note), images: images.filter((path) => !kept.includes(path)) };
}

export function mergeTodoNote(from: string, mine: string, latest: string): string {
  return mergeNote(from, mine, latest).note;
}

export function applyNoteEdit<T extends Edited>(todo: T, note: string, from: string | undefined): TodoEdit<T> {
  if (from === undefined) return { todo: updateTodoNote(todo, note), lost: "", images: [] };
  const merged = mergeNote(from, note, todo.note ?? "");
  return { todo: updateTodoNote(todo, merged.note), lost: merged.lost, images: merged.images };
}

export function applyTitleEdit<T extends Edited>(todo: T, title: string, from: string | undefined): TodoEdit<T> {
  if (title === from || title === todo.title) return { todo, lost: "", images: [] };
  const renamed = { ...todo, title };
  if (from === undefined || todo.title === from) return { todo: renamed, lost: "", images: [] };
  const note = todo.note ?? "";
  const text = textOf(note);
  if (holds(text, todo.title)) return { todo: renamed, lost: "", images: [] };
  const wanted = [text, todo.title].filter(Boolean).join(JOINER);
  const next = composeTodoNote(wanted, noteImagePaths(note), imageLabelOf(note));
  return { todo: updateTodoNote(renamed, next), lost: leftOut(wanted, next), images: [] };
}

export function editTodoNote(todo: TodoItem, note: string, from: string | undefined): TodoItem {
  return applyNoteEdit(todo, note, from).todo;
}

export function editTodoTitle(todo: TodoItem, title: string, from: string | undefined): TodoItem {
  return applyTitleEdit(todo, title, from).todo;
}

export function editLoss(kind: TodoEditLoss["kind"], title: string, lost: string, images: readonly string[] = []): TodoEditLoss | null {
  if (!lost && images.length === 0) return null;
  return { kind, title, lost, ...(images.length > 0 ? { images } : {}) };
}

export function noteEditLoss(target: TodoItem | undefined, gone: TodoItem | undefined, note: string, from: string | undefined): TodoEditLoss | null {
  if (!target) return editLoss("todoGone", gone?.title ?? "", typedNote(from, note), addedImages(from, note));
  const edit = applyNoteEdit(target, note, from);
  return editLoss("noteFull", target.title, edit.lost, edit.images);
}

export function titleEditLoss(target: TodoItem | undefined, gone: TodoItem | undefined, title: string, from: string | undefined): TodoEditLoss | null {
  if (target) return editLoss("noteFull", title, applyTitleEdit(target, title, from).lost);
  return editLoss("todoGone", gone?.title ?? from ?? "", from === undefined || title === from ? "" : title);
}

export function typedNote(from: string | undefined, note: string): string {
  if (from === undefined) return "";
  const text = textOf(note);
  return text === textOf(from) ? "" : text;
}

export function addedImages(from: string | undefined, note: string): string[] {
  if (from === undefined) return [];
  const known = noteImagePaths(from);
  return noteImagePaths(note).filter((path) => !known.includes(path));
}
