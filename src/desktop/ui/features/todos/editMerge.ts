import { updateTodoNote } from "./normalize.ts";
import { composeTodoNote, noteImagePaths, stripNoteImages } from "./noteImages.ts";
import type { TodoItem } from "./types";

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

export function mergeTodoNote(from: string, mine: string, latest: string): string {
  if (latest === from) return mine;
  const text = mergeText(textOf(from), textOf(mine), textOf(latest));
  const latestImages = noteImagePaths(latest);
  const images = mergeImages(noteImagePaths(from), noteImagePaths(mine), latestImages);
  if (text === textOf(latest) && images.join("\n") === latestImages.join("\n")) return latest;
  return composeTodoNote(text, images, imageLabelOf(mine) ?? imageLabelOf(latest));
}

export function editTodoNote(todo: TodoItem, note: string, from: string | undefined): TodoItem {
  return updateTodoNote(todo, from === undefined ? note : mergeTodoNote(from, note, todo.note ?? ""));
}

export function editTodoTitle(todo: TodoItem, title: string, from: string | undefined): TodoItem {
  if (title === from || title === todo.title) return todo;
  const renamed = { ...todo, title };
  if (from === undefined || todo.title === from) return renamed;
  const note = todo.note ?? "";
  const text = textOf(note);
  if (holds(text, todo.title)) return renamed;
  return updateTodoNote(renamed, composeTodoNote([text, todo.title].filter(Boolean).join(JOINER), noteImagePaths(note), imageLabelOf(note)));
}
