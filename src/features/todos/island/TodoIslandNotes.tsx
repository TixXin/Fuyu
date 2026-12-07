import { useEffect, useMemo, useRef, useState } from "react";
import { aiV1 } from "@fuyu/plugin-services";
import { ChevronLeft, FileText, Image, LoaderCircle, Pin, Plus, Sparkles, Trash2 } from "lucide-react";
import { useErrorText, useTranslation } from "../../../i18n";
import { useIslandBack } from "../../../lib/island-back/useIslandBack";
import { visibilityInterval } from "../../../lib/useVisibilityInterval";
import { windowServices } from "../../plugin-kernel/services";
import { formatNoteImage, removeNoteImageTag } from "../noteImages.ts";
import { cleanGeneratedTitle, formatNoteTime, readNoteSummary, sortTodoNotes } from "../notes.ts";
import type { TodoNote } from "../types";
import { useTodoImageUpload } from "../useTodoImageUpload";
import { TodoNoteImages } from "./TodoNoteImages";
import "./TodoIslandNotes.css";

const ai = windowServices.get(aiV1);
const TITLE_SYSTEM_PROMPT =
  "Summarize the note into one concise plain-text title (6 to 16 Chinese characters or 3 to 7 English words) in the same language as the note. Output only the title, with no quotes, markdown, or trailing punctuation.";

type TodoIslandNotesProps = {
  notes: readonly TodoNote[];
  initialEditingId?: string | null;
  onCreateNote: (content?: string) => TodoNote;
  onUpdateNote: (id: string, content: string) => void;
  onUpdateNoteTitle?: (id: string, title: string) => void;
  onTogglePinNote: (id: string) => void;
  onDeleteNote: (id: string) => void;
  onRemoveNoteImage?: (id: string, path: string) => void;
};

function isMissingAiError(error: unknown) {
  if (!error || typeof error !== "object") return false;
  const code = "code" in error && typeof error.code === "string" ? error.code : "";
  return (
    code === "not-ready" ||
    code === "service-unavailable" ||
    code === "unavailable" ||
    code === "translation.noKey" ||
    code === "translation.noAddress" ||
    code === "translation.urlEmpty" ||
    code === "translation.noModel"
  );
}

export function TodoIslandNotes({
  notes,
  initialEditingId = null,
  onCreateNote,
  onUpdateNote,
  onUpdateNoteTitle,
  onTogglePinNote,
  onDeleteNote,
  onRemoveNoteImage,
}: TodoIslandNotesProps) {
  const t = useTranslation();
  const errorText = useErrorText();
  const text = t.todoIsland;
  const [editingId, setEditingId] = useState<string | null>(initialEditingId);
  const [titleDraft, setTitleDraft] = useState("");
  const [generatingTitle, setGeneratingTitle] = useState(false);
  const [titleError, setTitleError] = useState("");
  const [now, setNow] = useState(() => Date.now());
  const draftIdRef = useRef<string | null>(null);
  const generateSeqRef = useRef(0);
  const sorted = useMemo(() => sortTodoNotes(notes), [notes]);
  const pinnedNotes = useMemo(() => sorted.filter((note) => note.pinned), [sorted]);
  const regularNotes = useMemo(() => sorted.filter((note) => !note.pinned), [sorted]);
  const editingNote = editingId ? notes.find((note) => note.id === editingId) ?? null : null;
  const editingRef = useRef<TodoNote | null>(editingNote);
  editingRef.current = editingNote;
  const deleteNoteRef = useRef(onDeleteNote);
  deleteNoteRef.current = onDeleteNote;

  useEffect(() => {
    if (editingId && !editingNote) {
      setEditingId(null);
      if (draftIdRef.current === editingId) draftIdRef.current = null;
    }
  }, [editingId, editingNote]);

  useEffect(() => {
    generateSeqRef.current += 1;
    setGeneratingTitle(false);
    setTitleError("");
    setTitleDraft(editingRef.current?.title ?? "");
  }, [editingId]);

  useEffect(() => visibilityInterval(() => setNow(Date.now()), 60_000), []);

  useEffect(
    () => () => {
      const current = editingRef.current;
      if (current && draftIdRef.current === current.id && !readNoteSummary(current.content, current.title).hasContent) {
        deleteNoteRef.current(current.id);
      }
    },
    [],
  );

  const upload = useTodoImageUpload({
    ocr: false,
    onImported: (items) => {
      const current = editingRef.current;
      if (!current) return;
      const tags = items.map((item) => formatNoteImage(item.path, text.imageLabel)).filter(Boolean);
      if (tags.length === 0) return;
      const base = current.content.trimEnd();
      onUpdateNote(current.id, base ? `${base}\n${tags.join("\n")}` : tags.join("\n"));
    },
  });

  const startNewNote = () => {
    const created = onCreateNote("");
    draftIdRef.current = created.id;
    setTitleDraft("");
    setEditingId(created.id);
  };

  const openNote = (note: TodoNote) => {
    draftIdRef.current = null;
    setTitleDraft(note.title ?? "");
    setEditingId(note.id);
  };

  const closeEditor = () => {
    const current = editingRef.current;
    if (current && draftIdRef.current === current.id && !readNoteSummary(current.content, current.title).hasContent) {
      onDeleteNote(current.id);
    }
    draftIdRef.current = null;
    setEditingId(null);
  };
  useIslandBack(editingNote !== null, closeEditor, 1);

  const generateTitle = async () => {
    const current = editingRef.current;
    if (!current || generatingTitle) return;
    const body = readNoteSummary(current.content).body;
    if (!body) return;
    const seq = ++generateSeqRef.current;
    setGeneratingTitle(true);
    setTitleError("");
    try {
      const status = await ai.status({});
      if (seq !== generateSeqRef.current) return;
      if (!status.ready) {
        setTitleError(text.notes.titleAiUnavailable);
        return;
      }
      const answer = await ai.ask({
        messages: [{ role: "user", text: body.slice(0, 4000) }],
        system: TITLE_SYSTEM_PROMPT,
      });
      if (seq !== generateSeqRef.current) return;
      const generated = cleanGeneratedTitle(answer.text);
      if (generated) {
        setTitleDraft(generated);
        onUpdateNoteTitle?.(current.id, generated);
      }
    } catch (error) {
      if (seq !== generateSeqRef.current) return;
      setTitleError(isMissingAiError(error) ? text.notes.titleAiUnavailable : errorText(error));
    } finally {
      if (seq === generateSeqRef.current) setGeneratingTitle(false);
    }
  };

  if (editingNote) {
    const hasBodyText = readNoteSummary(editingNote.content).body.length > 0;
    return (
      <div className="todo-notes todo-notes--editing">
        <div className="todo-notes__editor-bar">
          <button
            className="island-list-chip todo-island__back"
            type="button"
            aria-pressed="true"
            aria-label={text.notes.backToNotes}
            onClick={closeEditor}
          >
            <ChevronLeft size={14} strokeWidth={2} aria-hidden="true" />
            <span>{text.note}</span>
          </button>
          <div className="todo-notes__editor-actions">
            <button
              className={editingNote.pinned ? "island-list-icon-button todo-notes__pin todo-notes__pin--active" : "island-list-icon-button todo-notes__pin"}
              type="button"
              aria-pressed={Boolean(editingNote.pinned)}
              aria-label={editingNote.pinned ? text.notes.unpin : text.notes.pin}
              onClick={() => onTogglePinNote(editingNote.id)}
            >
              <Pin size={14} strokeWidth={1.8} aria-hidden="true" />
            </button>
            <button
              className="island-list-icon-button todo-notes__delete"
              type="button"
              aria-label={text.notes.deleteNote}
              onClick={() => {
                draftIdRef.current = null;
                setEditingId(null);
                onDeleteNote(editingNote.id);
              }}
            >
              <Trash2 size={14} strokeWidth={1.8} aria-hidden="true" />
            </button>
          </div>
        </div>
        <div className="todo-notes__title-group">
          <div className="todo-notes__title-row">
            <input
              className="todo-notes__title-input"
              type="text"
              maxLength={120}
              value={titleDraft}
              placeholder={text.notes.titlePlaceholder}
              aria-label={text.notes.titleLabel}
              spellCheck={false}
              onChange={(event) => {
                const value = event.currentTarget.value;
                setTitleDraft(value);
                setTitleError("");
                onUpdateNoteTitle?.(editingNote.id, value);
              }}
            />
            <button
              className={generatingTitle ? "island-list-icon-button todo-notes__generate todo-notes__generate--busy" : "island-list-icon-button todo-notes__generate"}
              type="button"
              disabled={!hasBodyText || generatingTitle}
              aria-label={generatingTitle ? text.notes.generatingTitle : text.notes.generateTitle}
              onClick={() => void generateTitle()}
            >
              {generatingTitle
                ? <LoaderCircle size={14} strokeWidth={1.8} aria-hidden="true" />
                : <Sparkles size={14} strokeWidth={1.8} aria-hidden="true" />}
            </button>
          </div>
          {titleError && <div className="todo-notes__title-error" role="alert">{titleError}</div>}
        </div>
        <div
          className={upload.dragOver ? "todo-island__daily todo-island__daily--drop" : "todo-island__daily"}
          {...upload.dragProps}
        >
          <textarea
            className="todo-island__note"
            value={editingNote.content}
            placeholder={text.notes.editorPlaceholder}
            aria-label={t.notebook.dailyNoteLabel}
            spellCheck={false}
            autoFocus
            onChange={(event) => onUpdateNote(editingNote.id, event.currentTarget.value)}
            onPaste={upload.handlePaste}
          />
          <TodoNoteImages
            text={editingNote.content}
            reading={upload.reading}
            error={upload.error}
            onRemove={(path) => {
              if (onRemoveNoteImage) {
                onRemoveNoteImage(editingNote.id, path);
              } else {
                onUpdateNote(editingNote.id, removeNoteImageTag(editingNote.content, path));
              }
            }}
          />
        </div>
      </div>
    );
  }

  const renderRow = (note: TodoNote) => {
    const summary = readNoteSummary(note.content, note.title);
    const title = summary.title || (summary.imageCount > 0 ? text.hasImages(summary.imageCount) : text.notes.untitled);
    return (
      <div
        key={note.id}
        className={note.pinned ? "todo-notes__row todo-notes__row--pinned" : "todo-notes__row"}
        role="listitem"
        data-note-id={note.id}
        data-pinned={note.pinned ? "true" : undefined}
      >
        <button
          className="todo-notes__open"
          type="button"
          onClick={() => openNote(note)}
        >
          <span className="todo-notes__title">{title}</span>
          <span className="todo-notes__meta">
            <span className="todo-notes__time">{formatNoteTime(note.modifiedAt, now, t.common.ago)}</span>
            {summary.preview && <span className="todo-notes__preview">{summary.preview}</span>}
            {summary.imageCount > 0 && (
              <span className="todo-notes__images" aria-label={text.hasImages(summary.imageCount)}>
                <Image size={11} strokeWidth={1.8} aria-hidden="true" />
                {summary.imageCount}
              </span>
            )}
          </span>
        </button>
        <div className="todo-notes__actions">
          <button
            className={note.pinned ? "todo-notes__action todo-notes__pin todo-notes__pin--active" : "todo-notes__action todo-notes__pin"}
            type="button"
            aria-pressed={Boolean(note.pinned)}
            aria-label={note.pinned ? text.notes.unpin : text.notes.pin}
            onClick={() => onTogglePinNote(note.id)}
          >
            <Pin size={13} strokeWidth={1.8} aria-hidden="true" />
          </button>
          <button
            className="todo-notes__action todo-notes__delete"
            type="button"
            aria-label={text.notes.deleteNote}
            onClick={() => onDeleteNote(note.id)}
          >
            <Trash2 size={13} strokeWidth={1.8} aria-hidden="true" />
          </button>
        </div>
      </div>
    );
  };

  return (
    <div className="todo-notes">
      <button className="todo-notes__add" type="button" onClick={startNewNote}>
        <Plus size={14} strokeWidth={2} aria-hidden="true" />
        <span>{text.notes.newNote}</span>
      </button>
      {sorted.length === 0 ? (
        <div className="island-list-empty todo-island__empty">
          <span className="island-list-empty__icon" aria-hidden="true"><FileText size={20} strokeWidth={1.8} /></span>
          <strong>{text.notes.emptyTitle}</strong>
          <small>{text.notes.emptyHint}</small>
        </div>
      ) : (
        <div className="todo-notes__list" role="list">
          {pinnedNotes.length > 0 && (
            <>
              <div className="todo-island__section-label">{text.notes.pinnedSection}</div>
              {pinnedNotes.map(renderRow)}
              {regularNotes.length > 0 && <div className="todo-island__section-label">{text.notes.allSection}</div>}
            </>
          )}
          {regularNotes.map(renderRow)}
        </div>
      )}
    </div>
  );
}
