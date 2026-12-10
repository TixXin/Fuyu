import { useRef } from "react";
import { ImagePlus, Plus } from "lucide-react";
import { RowMenu } from "../../../components/list/RowMenu";
import { useTranslation } from "../../../i18n";
import { TodoDatePicker } from "../TodoDatePicker";
import { ACCEPTED_TODO_IMAGE_TYPES, buildSplitImageTasks, noteImagePaths } from "../noteImages.ts";
import type { AddTodoOptions } from "../types";
import { useTodoComposerImages } from "../useTodoImageUpload";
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
  onAddTodo: (project?: string, options?: AddTodoOptions) => boolean;
}) {
  const t = useTranslation();
  const text = t.todoIsland;
  const later = draftDate !== null && draftDate > currentDate;
  const textInputRef = useRef<HTMLInputElement>(null);
  const fileInputRef = useRef<HTMLInputElement>(null);
  const composer = useTodoComposerImages({
    draft,
    fallbackPrefix: text.imageTaskFallback,
    onDraftChange,
    onAfterImport: () => textInputRef.current?.focus(),
  });
  const { upload } = composer;

  const submit = () => {
    if (upload.reading) return;
    const projectArg = target === INBOX ? undefined : target;
    if (!composer.hasPayload()) {
      if (projectArg === undefined) onAddTodo();
      else onAddTodo(projectArg);
      return;
    }
    composer.consumeSubmission(text.imageLabel, (submission) => {
      const added = onAddTodo(projectArg, {
        ...(submission.fallbackTitle ? { title: submission.fallbackTitle } : {}),
        ...(submission.note ? { note: submission.note } : {}),
        date: draftDate,
      });
      if (added && submission.fallbackTitle) onDraftChange("");
      return added;
    });
  };

  const splitIntoTasks = () => {
    const projectArg = target === INBOX ? undefined : target;
    const left = composer.splitImages((images) =>
      buildSplitImageTasks(draft, images, { fallbackPrefix: text.imageTaskFallback, imageLabel: text.imageLabel }, Date.now())
        .filter((task) => onAddTodo(projectArg, { title: task.title, note: task.note, date: draftDate, createdAt: task.createdAt }))
        .flatMap((task) => noteImagePaths(task.note)),
    );
    if (left === 0) onDraftChange("");
  };

  const hasMediaBar = composer.draftImages.length > 0 || upload.reading || Boolean(upload.error);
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
            paths={composer.draftImages.map((item) => item.path)}
            reading={upload.reading}
            error={upload.error}
            onRemove={composer.removeImage}
            onSplit={splitIntoTasks}
          />
        </div>
      )}
    </>
  );
}
