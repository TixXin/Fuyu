import { useEffect, useMemo, useRef, useState } from "react";
import { Check, FileText, ImagePlus, Play, Plus, Square, X } from "lucide-react";
import { useTranslation } from "../../../i18n";
import { MAX_TODO_NOTE_LENGTH, MAX_TODO_SUBTASKS } from "../normalize.ts";
import {
  ACCEPTED_TODO_IMAGE_TYPES,
  composeTodoNote,
  extractOcrTodoFields,
  formatNoteImage,
  noteImagePaths,
  stripNoteImages,
} from "../noteImages.ts";
import { keepSubtaskDraft, subtaskDraft as storedSubtaskDraft } from "../subtaskDrafts.ts";
import type { TodoItem } from "../types";
import { pruneOverflowTodoImages, useTodoImageUpload } from "../useTodoImageUpload";
import { TodoNoteImages } from "./TodoNoteImages";
import "./TodoSubtaskPanel.css";
import { isImeKey } from "../../../lib/imeKey";

export function TodoSubtaskPanel({
  todo,
  editable,
  activeSubtaskId = null,
  elapsed = null,
  onAddSubtask,
  onStartSubtask,
  onToggleSubtask,
  onDeleteSubtask,
  onUpdateTodoNote,
}: {
  todo: TodoItem;
  editable: boolean;
  activeSubtaskId?: string | null;
  elapsed?: string | null;
  onAddSubtask?: (todoId: string, title: string) => void;
  onStartSubtask?: (todoId: string, subtaskId: string) => void;
  onToggleSubtask?: (todoId: string, subtaskId: string) => void;
  onDeleteSubtask?: (todoId: string, subtaskId: string) => void;
  onUpdateTodoNote?: (todoId: string, note: string, from?: string) => void;
}) {
  const t = useTranslation();
  const text = t.todoIsland;
  const subtasks = todo.subtasks ?? [];
  const imagePaths = useMemo(() => noteImagePaths(todo.note), [todo.note]);
  const cleanNote = useMemo(() => stripNoteImages(todo.note), [todo.note]);
  const [subtaskDraft, setSubtaskDraft] = useState(() => storedSubtaskDraft(todo.id));
  const changeSubtaskDraft = (value: string) => {
    setSubtaskDraft(value);
    keepSubtaskDraft(todo.id, value);
  };
  const [noteEdit, setNoteEdit] = useState<{ from: string; draft: string } | null>(null);
  const noteEditRef = useRef(noteEdit);
  noteEditRef.current = noteEdit;
  const noteRef = useRef(todo.note ?? "");
  noteRef.current = todo.note ?? "";
  const fileInputRef = useRef<HTMLInputElement>(null);

  const upload = useTodoImageUpload({
    ocr: true,
    onImported: (items) => {
      const stored = noteRef.current;
      const edit = noteEditRef.current;
      const nextImages = [...new Set([...noteImagePaths(stored), ...items.map((item) => item.path)])];
      const recognized = items
        .map((item) => extractOcrTodoFields(item.text))
        .map((entry) => entry.note || entry.title)
        .filter(Boolean)
        .join(" · ");
      const storedText = stripNoteImages(stored);
      const nextText = !storedText && !edit?.draft.trim() ? recognized : storedText;
      if (edit && nextText !== storedText) setNoteEdit({ from: nextText, draft: nextText });
      const composed = composeTodoNote(nextText, nextImages, text.imageLabel);
      pruneOverflowTodoImages(items.map((item) => item.path), composed);
      onUpdateTodoNote?.(todo.id, composed, stored);
    },
  });

  const submitSubtask = () => {
    const trimmed = subtaskDraft.trim();
    if (!trimmed) return;
    onAddSubtask?.(todo.id, trimmed);
    changeSubtaskDraft("");
  };

  const commitNote = () => {
    const edit = noteEditRef.current;
    if (!edit) return;
    noteEditRef.current = null;
    setNoteEdit(null);
    if (edit.draft === edit.from) return;
    const images = imagePaths.map((path) => formatNoteImage(path, text.imageLabel));
    const whole = (value: string) => [value, ...images].filter(Boolean).join(" ");
    onUpdateTodoNote?.(todo.id, whole(edit.draft), whole(edit.from));
  };
  const commitNoteRef = useRef(commitNote);
  commitNoteRef.current = commitNote;
  useEffect(() => () => commitNoteRef.current(), []);

  const removeImage = (removedPath: string) => {
    const nextImages = imagePaths.filter((path) => path !== removedPath);
    onUpdateTodoNote?.(todo.id, composeTodoNote(cleanNote, nextImages, text.imageLabel), todo.note);
  };

  return (
    <div className="todo-island-row__details">
      {subtasks.length > 0 && (
        <div className="todo-subtask-list" role="list">
          {subtasks.map((subtask) => {
            const isSubtaskActive = editable && !subtask.completed && activeSubtaskId === subtask.id;
            const rowClass = [
              "todo-subtask",
              subtask.completed ? "todo-subtask--done" : "",
              isSubtaskActive ? "todo-subtask--active" : "",
            ].filter(Boolean).join(" ");
            return (
              <div
                key={subtask.id}
                className={rowClass}
                role="listitem"
                data-subtask-id={subtask.id}
              >
                <button
                  className="todo-subtask__check"
                  type="button"
                  aria-pressed={subtask.completed}
                  disabled={!editable}
                  aria-label={t.todo.actionOnTask(subtask.completed ? t.todo.markIncomplete : t.todo.complete, subtask.title)}
                  onClick={() => onToggleSubtask?.(todo.id, subtask.id)}
                >
                  {subtask.completed && <Check size={10} strokeWidth={2.6} aria-hidden="true" />}
                </button>
                <span className="todo-subtask__title">{subtask.title}</span>
                {editable && onStartSubtask && !subtask.completed && (
                  isSubtaskActive ? (
                    <button
                      className="todo-subtask__stop"
                      type="button"
                      aria-label={t.todo.actionOnTask(t.todo.stop, subtask.title)}
                      onClick={() => onStartSubtask(todo.id, subtask.id)}
                    >
                      <Square size={8} strokeWidth={0} fill="currentColor" aria-hidden="true" />
                      <span className="todo-subtask__stop-state">{elapsed ? text.inProgressElapsed(elapsed) : text.inProgress}</span>
                      <span className="todo-subtask__stop-action">{t.todo.stop}</span>
                    </button>
                  ) : (
                    <button
                      className="todo-subtask__start"
                      type="button"
                      aria-label={t.todo.actionOnTask(t.todo.start, subtask.title)}
                      onClick={() => onStartSubtask(todo.id, subtask.id)}
                    >
                      <Play size={11} strokeWidth={2} aria-hidden="true" />
                    </button>
                  )
                )}
                {editable && (
                  <button
                    className="todo-subtask__delete"
                    type="button"
                    aria-label={t.todo.deleteSubtask(subtask.title)}
                    onClick={() => onDeleteSubtask?.(todo.id, subtask.id)}
                  >
                    <X size={12} strokeWidth={1.8} aria-hidden="true" />
                  </button>
                )}
              </div>
            );
          })}
        </div>
      )}
      {editable && subtasks.length < MAX_TODO_SUBTASKS && (
        <div className="todo-subtask-composer">
          <Plus size={12} strokeWidth={2} aria-hidden="true" />
          <input
            className="todo-subtask-composer__input"
            value={subtaskDraft}
            placeholder={text.addSubtaskPlaceholder}
            aria-label={text.addSubtaskPlaceholder}
            onChange={(event) => changeSubtaskDraft(event.currentTarget.value)}
            onKeyDown={(event) => {
              if (event.key === "Enter" && !isImeKey(event)) {
                event.preventDefault();
                submitSubtask();
              }
            }}
          />
        </div>
      )}
      {editable ? (
        <div
          className={upload.dragOver ? "todo-subtask-note todo-subtask-note--drop" : "todo-subtask-note"}
          {...upload.dragProps}
        >
          <FileText size={12} strokeWidth={1.8} aria-hidden="true" />
          <input
            className="todo-subtask-note__input"
            value={noteEdit?.draft ?? cleanNote}
            maxLength={MAX_TODO_NOTE_LENGTH}
            placeholder={text.itemNotePlaceholder}
            aria-label={text.itemNoteLabel}
            onFocus={() => setNoteEdit({ from: cleanNote, draft: cleanNote })}
            onChange={(event) => setNoteEdit({ from: noteEdit?.from ?? cleanNote, draft: event.currentTarget.value })}
            onPaste={upload.handlePaste}
            onBlur={commitNote}
            onKeyDown={(event) => {
              if (event.key === "Enter" && !isImeKey(event)) {
                event.preventDefault();
                event.currentTarget.blur();
              }
            }}
          />
          <button
            type="button"
            className="todo-subtask-note__attach"
            aria-label={text.attachNoteImage}
            title={text.attachNoteImage}
            disabled={upload.reading}
            onClick={() => fileInputRef.current?.click()}
          >
            <ImagePlus size={12} strokeWidth={1.8} aria-hidden="true" />
          </button>
          <input
            ref={fileInputRef}
            type="file"
            accept={ACCEPTED_TODO_IMAGE_TYPES}
            multiple
            hidden
            tabIndex={-1}
            onChange={(event) => {
              const files = Array.from(event.currentTarget.files ?? []);
              event.currentTarget.value = "";
              if (files.length > 0) void upload.uploadFiles(files);
            }}
          />
        </div>
      ) : cleanNote ? (
        <div className="todo-subtask-note todo-subtask-note--readonly">
          <FileText size={12} strokeWidth={1.8} aria-hidden="true" />
          <span className="todo-subtask-note__text">{cleanNote}</span>
        </div>
      ) : null}
      <TodoNoteImages
        text={todo.note}
        reading={editable && upload.reading}
        error={editable ? upload.error : null}
        onRemove={editable && onUpdateTodoNote ? removeImage : undefined}
      />
    </div>
  );
}
