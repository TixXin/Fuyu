import { updateTodoNote } from "./normalize.ts";
import { composeTodoNote, noteImagePaths, stripNoteImages } from "./noteImages.ts";
import type { TodoItem } from "./types";

export type TodoEdit = { todo: TodoItem; lost: string };
export type TodoEditLoss = { kind: "noteFull" | "todoGone"; title: string; lost: string };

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

function mergeNote(from: string, mine: string, latest: string): { note: string; lost: string } {
  const text = mergeText(textOf(from), textOf(mine), textOf(latest));
  const latestImages = noteImagePaths(latest);
  const images = mergeImages(noteImagePaths(from), noteImagePaths(mine), latestImages);
  if (text === textOf(latest) && images.join("\n") === latestImages.join("\n")) return { note: latest, lost: "" };
  const note = composeTodoNote(text, images, imageLabelOf(mine) ?? imageLabelOf(latest));
  return { note, lost: leftOut(text, note) };
}

export function mergeTodoNote(from: string, mine: string, latest: string): string {
  return mergeNote(from, mine, latest).note;
}

export function applyNoteEdit(todo: TodoItem, note: string, from: string | undefined): TodoEdit {
  if (from === undefined) return { todo: updateTodoNote(todo, note), lost: "" };
  const merged = mergeNote(from, note, todo.note ?? "");
  return { todo: updateTodoNote(todo, merged.note), lost: merged.lost };
}

export function applyTitleEdit(todo: TodoItem, title: string, from: string | undefined): TodoEdit {
  if (title === from || title === todo.title) return { todo, lost: "" };
  const renamed = { ...todo, title };
  if (from === undefined || todo.title === from) return { todo: renamed, lost: "" };
  const note = todo.note ?? "";
  const text = textOf(note);
  if (holds(text, todo.title)) return { todo: renamed, lost: "" };
  const wanted = [text, todo.title].filter(Boolean).join(JOINER);
  const next = composeTodoNote(wanted, noteImagePaths(note), imageLabelOf(note));
  return { todo: updateTodoNote(renamed, next), lost: leftOut(wanted, next) };
}

export function editTodoNote(todo: TodoItem, note: string, from: string | undefined): TodoItem {
  return applyNoteEdit(todo, note, from).todo;
}

export function editTodoTitle(todo: TodoItem, title: string, from: string | undefined): TodoItem {
  return applyTitleEdit(todo, title, from).todo;
}

export function noteEditLoss(target: TodoItem | undefined, gone: TodoItem | undefined, note: string, from: string | undefined): TodoEditLoss | null {
  const lost = target ? applyNoteEdit(target, note, from).lost : typedNote(from, note);
  return lost ? { kind: target ? "noteFull" : "todoGone", title: (target ?? gone)?.title ?? "", lost } : null;
}

export function titleEditLoss(target: TodoItem | undefined, gone: TodoItem | undefined, title: string, from: string | undefined): TodoEditLoss | null {
  const lost = target ? applyTitleEdit(target, title, from).lost : from === undefined || title === from ? "" : title;
  return lost ? { kind: target ? "noteFull" : "todoGone", title: target ? title : gone?.title ?? from ?? "", lost } : null;
}

export function typedNote(from: string | undefined, note: string): string {
  if (from === undefined) return "";
  const text = textOf(note);
  return text === textOf(from) ? "" : text;
}
