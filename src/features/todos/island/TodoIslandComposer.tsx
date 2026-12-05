import { useEffect, useRef, useState } from "react";
import { ImagePlus, Plus } from "lucide-react";
import { RowMenu } from "../../../components/list/RowMenu";
import { useTranslation } from "../../../i18n";
import { TodoDatePicker } from "../TodoDatePicker";
import {
  ACCEPTED_TODO_IMAGE_TYPES,
  applyOcrToComposerDraft,
  buildSplitImageTasks,
  composerFallbackTitle,
  composeTodoNote,
  defaultImageTodoTitle,
  noteImagePaths,
  rebuildOcrDraftNote,
} from "../noteImages.ts";
import type { AddTodoOptions } from "../types";
import { discardTodoImages, useTodoImageUpload, type UploadedTodoImage } from "../useTodoImageUpload";
import { TodoNoteImageStrip } from "./TodoNoteImages";
import { INBOX } from "./TodoProjectFilter";

export function TodoIslandComposer({
  draft,
  draftDate,
  currentDate,
  target,
  projects,
  onDraftChange,
  onDraftDateChange,
  onPickTarget,
  onAddTodo,
}: {
  draft: string;
  draftDate: string | null;
  currentDate: string;
  target: string;
  projects: readonly string[];
  onDraftChange: (value: string) => void;
  onDraftDateChange: (date: string | null) => void;
  onPickTarget: (project: string) => void;
  onAddTodo: (project?: string, options?: AddTodoOptions) => void;
}) {
  const t = useTranslation();
  const text = t.todoIsland;
  const later = draftDate !== null && draftDate > currentDate;
  const [draftImages, setDraftImages] = useState<UploadedTodoImage[]>([]);
  const [draftNote, setDraftNote] = useState("");
  const draftImagesRef = useRef<UploadedTodoImage[]>([]);
  const draftRef = useRef(draft);
  draftRef.current = draft;
  const draftNoteRef = useRef(draftNote);
  draftNoteRef.current = draftNote;
  const textInputRef = useRef<HTMLInputElement>(null);
  const fileInputRef = useRef<HTMLInputElement>(null);

  useEffect(() => {
    return () => {
      if (draftImagesRef.current.length > 0) {
        const abandoned = draftImagesRef.current.map((item) => item.path);
        draftImagesRef.current = [];
        discardTodoImages(abandoned);
      }
    };
  }, []);

  const upload = useTodoImageUpload({
    ocr: true,
    onImported: (items) => {
      let nextDraft = draftRef.current;
      let nextNote = draftNoteRef.current;
      for (const item of items) {
        const merged = applyOcrToComposerDraft({
          draft: nextDraft,
          draftNote: nextNote,
          ocrText: item.text,
          fallbackTitle: defaultImageTodoTitle(text.imageTaskFallback, new Date(item.lastModified)),
        });
        nextDraft = merged.draft;
        nextNote = merged.draftNote;
      }
      const seen = new Set(draftImagesRef.current.map((entry) => entry.path));
      const fresh = items.filter((entry) => !seen.has(entry.path));
      const nextImages = [...draftImagesRef.current, ...fresh];
      draftImagesRef.current = nextImages;
      setDraftImages(nextImages);
      setDraftNote(nextNote);
      if (nextDraft !== draftRef.current) {
        onDraftChange(nextDraft);
      }
      textInputRef.current?.focus();
    },
  });

  const removeImage = (path: string) => {
    const next = draftImagesRef.current.filter((item) => item.path !== path);
    draftImagesRef.current = next;
    setDraftImages(next);
    setDraftNote(rebuildOcrDraftNote(draftRef.current, next));
    discardTodoImages([path]);
  };

  const submit = () => {
    if (upload.reading) return;
    const projectArg = target === INBOX ? undefined : target;
    const currentImages = draftImagesRef.current;
    if (currentImages.length === 0 && !draftNote.trim()) {
      if (projectArg === undefined) onAddTodo();
      else onAddTodo(projectArg);
      return;
    }
    const paths = currentImages.map((item) => item.path);
    const note = composeTodoNote(draftNote, paths, text.imageLabel);
    const fallbackTitle = composerFallbackTitle(draft, currentImages[0], text.imageTaskFallback);
    const effectiveTitle = (fallbackTitle ?? draft).trim();
    if (!effectiveTitle) return;
    draftImagesRef.current = [];
    const keptSet = new Set(noteImagePaths(note));
    const overflow = paths.filter((path) => !keptSet.has(path));
    if (overflow.length > 0) discardTodoImages(overflow);
    onAddTodo(projectArg, {
      ...(fallbackTitle ? { title: fallbackTitle } : {}),
      ...(note ? { note } : {}),
      date: draftDate,
    });
    if (fallbackTitle) onDraftChange("");
    setDraftImages([]);
    setDraftNote("");
  };

  const splitIntoTasks = () => {
    const currentImages = draftImagesRef.current;
    if (currentImages.length < 2 || upload.reading) return;
    const projectArg = target === INBOX ? undefined : target;
    const scheduledDate = draftDate;
    const tasks = buildSplitImageTasks(
      draft,
      currentImages,
      { fallbackPrefix: text.imageTaskFallback, imageLabel: text.imageLabel },
      Date.now(),
    );
    draftImagesRef.current = [];
    for (const task of tasks) {
      onAddTodo(projectArg, {
        title: task.title,
        note: task.note,
        date: scheduledDate,
        createdAt: task.createdAt,
      });
    }
    setDraftImages([]);
    setDraftNote("");
    onDraftChange("");
  };

  const hasMediaBar = draftImages.length > 0 || upload.reading || Boolean(upload.error);
  const composerClass = upload.dragOver
    ? "island-list-search todo-island__composer todo-island__composer--drop"
    : "island-list-search todo-island__composer";

  return (
    <>
      <form
        className={composerClass}
        {...upload.dragProps}
        onSubmit={(event) => {
          event.preventDefault();
          submit();
        }}
      >
        <Plus size={15} strokeWidth={2.1} aria-hidden="true" />
        <input
          ref={textInputRef}
          value={draft}
          placeholder={later ? text.addPlaceholderFor(draftDate) : text.addPlaceholder}
          aria-label={t.notebook.addTaskHint}
          title={text.projectHint}
          onChange={(event) => onDraftChange(event.currentTarget.value)}
          onPaste={upload.handlePaste}
        />
        <button
          type="button"
          className="todo-date-picker__button todo-island__image-pick"
          aria-label={text.attachImage}
          title={text.attachImage}
          disabled={upload.reading}
          onClick={() => fileInputRef.current?.click()}
        >
          <ImagePlus size={13} strokeWidth={1.9} aria-hidden="true" />
        </button>
        <RowMenu
          label={text.addToProject(target || text.noProject)}
          buttonClassName="todo-date-picker__button todo-island__project-pick"
          items={[INBOX, ...projects].map((project) => ({ key: `p:${project}`, label: project || text.noProject, onSelect: () => onPickTarget(project) }))}
        >
          {target || text.noProject}
        </RowMenu>
        <TodoDatePicker value={draftDate} today={currentDate} disabled={false} onChange={onDraftDateChange} labels={{ today: text.today, tomorrow: text.tomorrow }} />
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
      </form>
      {hasMediaBar && (
        <div className="todo-island__composer-media">
          <TodoNoteImageStrip
            paths={draftImages.map((item) => item.path)}
            reading={upload.reading}
            error={upload.error}
            onRemove={removeImage}
            onSplit={splitIntoTasks}
          />
        </div>
      )}
    </>
  );
}
