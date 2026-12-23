import { useEffect, useRef } from "react";
import { droppedNoteImages, unreferencedNoteImages, type TodoImageReferenceSources } from "./noteImages.ts";
import { todoFileData, todoNoticeImages } from "./todoStore.ts";
import { discardTodoImages } from "./useTodoImageUpload";

export function discardUnreferencedTodoImages(candidates: readonly string[], sources: TodoImageReferenceSources) {
  const file = todoFileData();
  const saved = file ? { ...file, dailyNote: sources.dailyNote ?? file.dailyNote, notes: sources.notes ?? file.notes } : {};
  const told = todoNoticeImages();
  const orphans = unreferencedNoteImages(unreferencedNoteImages(candidates, sources), saved).filter((path) => !told.includes(path));
  if (orphans.length > 0) discardTodoImages(orphans);
}

export function useTodoImageCleanup(sources: Required<TodoImageReferenceSources>) {
  const latest = useRef(sources);
  latest.current = sources;
  const seen = useRef(sources);
  const { todos, scheduled, notes, archives } = sources;

  useEffect(() => {
    const before = seen.current;
    seen.current = latest.current;
    discardUnreferencedTodoImages(droppedNoteImages(before, latest.current), latest.current);
  }, [todos, scheduled, notes, archives]);
}
