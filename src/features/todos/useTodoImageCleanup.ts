import { useEffect, useRef } from "react";
import { droppedNoteImages, type TodoImageReferenceSources } from "./noteImages.ts";
import { discardTodoImages } from "./useTodoImageUpload";

export function useTodoImageCleanup(sources: Required<TodoImageReferenceSources>) {
  const latest = useRef(sources);
  latest.current = sources;
  const seen = useRef(sources);
  const { todos, scheduled, archives } = sources;

  useEffect(() => {
    const before = seen.current;
    seen.current = latest.current;
    const dropped = droppedNoteImages(before, latest.current);
    if (dropped.length > 0) discardTodoImages(dropped);
  }, [todos, scheduled, archives]);
}
