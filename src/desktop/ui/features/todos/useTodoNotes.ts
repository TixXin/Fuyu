import { useCallback, useEffect, useState, type MutableRefObject } from "react";
import { removeNoteImageTag, type TodoImageReferenceSources } from "./noteImages.ts";
import {
  createTodoNote,
  deleteTodoNote,
  normalizeTodoNotes,
  projectDailyNoteFromNotes,
  seedNotesFromLegacy,
  syncDailyNoteIntoNotes,
  toggleTodoNotePin,
  updateTodoNoteContent,
  updateTodoNoteTitle,
} from "./notes.ts";
import { isTodoNotesSeeded, loadTodoNotes, markTodoNotesSeeded, saveTodoNotes } from "./storage.ts";
import { subscribeTodoFile } from "./todoStore.ts";
import type { TodoArchive, TodoNote } from "./types";
import { discardUnreferencedTodoImages } from "./useTodoImageCleanup";

type TodoNotesOptions = {
  dailyNote: string;
  currentDate: string;
  archives: readonly TodoArchive[];
  noteTemplate: string;
  latestSourcesRef: MutableRefObject<TodoImageReferenceSources>;
  onDailyNoteProjected?: (content: string) => void;
};

export function useTodoNotes({
  dailyNote,
  currentDate,
  archives,
  noteTemplate,
  latestSourcesRef,
  onDailyNoteProjected,
}: TodoNotesOptions) {
  const [notes, setNotes] = useState<TodoNote[]>(() => {
    const stored = loadTodoNotes();
    if (stored.length > 0) {
      if (!isTodoNotesSeeded()) markTodoNotesSeeded();
      return stored;
    }
    if (isTodoNotesSeeded()) return stored;
    const seeded = seedNotesFromLegacy({ notes: stored, dailyNote, currentDate, archives, noteTemplate });
    markTodoNotesSeeded();
    return seeded;
  });

  useEffect(
    () =>
      subscribeTodoFile((data, changed) => {
        if (changed.has("notes")) setNotes(normalizeTodoNotes(data.notes ?? []));
      }),
    [],
  );

  useEffect(() => {
    saveTodoNotes(notes);
  }, [notes]);

  const createNote = useCallback((content = "") => {
    const created = createTodoNote(content);
    setNotes((current) => [created, ...current]);
    return created;
  }, []);

  const syncDailyNote = useCallback(
    (content: string) => {
      setNotes((current) => {
        const next = syncDailyNoteIntoNotes(current, currentDate, content, { noteTemplate });
        latestSourcesRef.current = { ...latestSourcesRef.current, notes: next };
        return next;
      });
    },
    [currentDate, latestSourcesRef, noteTemplate],
  );

  const updateNote = useCallback((id: string, content: string) => {
    setNotes((current) => {
      const next = updateTodoNoteContent(current, id, content);
      latestSourcesRef.current = { ...latestSourcesRef.current, notes: next };
      const projected = projectDailyNoteFromNotes(
        current,
        next,
        currentDate,
        latestSourcesRef.current.dailyNote ?? "",
      );
      if (projected !== null) {
        latestSourcesRef.current = { ...latestSourcesRef.current, dailyNote: projected };
        onDailyNoteProjected?.(projected);
      }
      return next;
    });
  }, [currentDate, latestSourcesRef, onDailyNoteProjected]);

  const updateNoteTitle = useCallback((id: string, title: string) => {
    setNotes((current) => updateTodoNoteTitle(current, id, title));
  }, []);

  const togglePinNote = useCallback((id: string) => {
    setNotes((current) => toggleTodoNotePin(current, id));
  }, []);

  const deleteNote = useCallback((id: string) => {
    setNotes((current) => {
      const next = deleteTodoNote(current, id);
      const projected = projectDailyNoteFromNotes(
        current,
        next,
        currentDate,
        latestSourcesRef.current.dailyNote ?? "",
      );
      if (projected !== null) {
        latestSourcesRef.current = { ...latestSourcesRef.current, dailyNote: projected };
        onDailyNoteProjected?.(projected);
      }
      return next;
    });
  }, [currentDate, latestSourcesRef, onDailyNoteProjected]);

  const removeNoteImage = useCallback((id: string, targetPath: string) => {
    setNotes((current) => {
      const target = current.find((note) => note.id === id);
      if (!target) return current;
      const nextContent = removeNoteImageTag(target.content, targetPath);
      const next = updateTodoNoteContent(current, id, nextContent);
      latestSourcesRef.current = { ...latestSourcesRef.current, notes: next };
      const projected = projectDailyNoteFromNotes(
        current,
        next,
        currentDate,
        latestSourcesRef.current.dailyNote ?? "",
      );
      if (projected !== null) {
        latestSourcesRef.current = { ...latestSourcesRef.current, dailyNote: projected };
        onDailyNoteProjected?.(projected);
      }
      discardUnreferencedTodoImages([targetPath], latestSourcesRef.current);
      return next;
    });
  }, [currentDate, latestSourcesRef, onDailyNoteProjected]);

  return {
    notes,
    createNote,
    updateNote,
    updateNoteTitle,
    togglePinNote,
    deleteNote,
    removeNoteImage,
    syncDailyNote,
  };
}
