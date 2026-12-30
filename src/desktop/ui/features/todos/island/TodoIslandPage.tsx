import { useRef } from "react";
import { useTranslation } from "../../../i18n";
import { useIslandBack } from "../../../lib/island-back/useIslandBack";
import { readArchiveNote } from "../archiveNote.ts";
import { formatNoteImage, removeNoteImageTag } from "../noteImages.ts";
import { ScheduledTodoList } from "../ScheduledTodoList";
import { TodoDataNotice } from "../TodoDataNotice";
import type { TodoPageProps } from "../types";
import { useTodoDeleteConfirm } from "../useTodoDeleteConfirm";
import { useTodoImageUpload } from "../useTodoImageUpload";
import { useTodoPrefs } from "../useTodoPrefs";
import { TodoIslandArchive } from "./TodoIslandArchive";
import { TodoIslandHeader } from "./TodoIslandHeader";
import { TodoIslandNotes } from "./TodoIslandNotes";
import { TodoIslandTasks } from "./TodoIslandTasks";
import { TodoNoteImages } from "./TodoNoteImages";
import "../../../components/list/IslandList.css";
import "../../../components/list/IslandListOnyx.css";
import "./TodoIslandPage.css";
import "./TodoIslandRow.css";
import "./TodoIslandOnyx.css";

export function TodoIslandPage(props: TodoPageProps) {
  const t = useTranslation();
  const [prefs] = useTodoPrefs();
  const { pageMode, todos, selectedArchive } = props;
  const isReview = pageMode === "review";
  const shown = isReview ? selectedArchive?.todos ?? [] : todos;
  const reviewNote = isReview ? readArchiveNote(selectedArchive?.dailyNote) : null;
  const dailyNoteRef = useRef(props.dailyNote);
  dailyNoteRef.current = props.dailyNote;
  useIslandBack(isReview, props.onShowArchive);

  const deleteConfirm = useTodoDeleteConfirm({
    pageMode,
    todos,
    scheduledTodos: props.scheduledTodos,
    onDeleteTodo: props.onDeleteTodo,
    onDeleteScheduledTodo: props.onDeleteScheduledTodo,
    onClearDone: () => todos.filter((todo) => todo.completed).forEach((todo) => props.onDeleteTodo(todo.id)),
  });

  const dailyUpload = useTodoImageUpload({
    ocr: false,
    onImported: (items) => {
      const tags = items.map((item) => formatNoteImage(item.path, t.todoIsland.imageLabel)).filter(Boolean);
      if (tags.length === 0) return;
      const base = dailyNoteRef.current.trimEnd();
      props.onDailyNoteChange(base ? `${base}\n${tags.join("\n")}` : tags.join("\n"));
    },
  });

  const tasks = (
    <TodoIslandTasks
      todos={shown}
      editable={pageMode === "today"}
      draft={props.draft}
      draftDate={props.draftDate}
      currentDate={props.currentDate}
      activeTodoId={props.activeTodoId}
      enableTodoReorder={props.enableTodoReorder}
      scrollStartRows={props.scrollStartRows}
      onDraftChange={props.onDraftChange}
      onDraftDateChange={props.onDraftDateChange}
      onAddTodo={props.onAddTodo}
      projects={props.projects}
      pinnedProjects={props.pinnedProjects}
      defaultProject={props.defaultProject}
      onCreateProject={props.canCreateProject ? props.onCreateProject : undefined}
      onRenameProject={props.onRenameProject}
      onTogglePinProject={props.onTogglePinProject}
      onReorderProject={props.onReorderProject}
      onToggleTodo={props.onToggleTodo}
      onUpdateTodo={props.onUpdateTodo}
      onTagTodo={props.onTagTodo}
      onStartTodo={props.onStartTodo}
      onDeleteTodo={deleteConfirm.requestDeleteTodo}
      confirmDeleteId={deleteConfirm.confirmTodoId}
      onCancelConfirmDelete={deleteConfirm.cancelConfirm}
      onReorderTodo={props.onReorderTodo}
      onMoveTodoProject={props.onMoveTodoProject}
      onAddSubtask={props.onAddSubtask}
      onStartSubtask={props.onStartSubtask}
      onToggleSubtask={props.onToggleSubtask}
      onDeleteSubtask={props.onDeleteSubtask}
      onUpdateTodoNote={props.onUpdateTodoNote}
    />
  );

  return (
    <section className={`todo-island todo-island--${pageMode}`} aria-label={t.notebook.sectionLabel}>
      <TodoIslandHeader
        pageMode={pageMode}
        openCount={todos.filter((todo) => !todo.completed).length}
        doneCount={todos.filter((todo) => todo.completed).length}
        scheduledCount={props.scheduledTodos.length}
        saveState={props.saveState}
        selectedArchive={selectedArchive}
        onShowToday={props.onShowToday}
        onShowDaily={props.onShowDaily}
        onShowUpcoming={props.onShowUpcoming}
        onShowArchive={props.onShowArchive}
        onSaveToday={props.onSaveToday}
        onClearDone={deleteConfirm.requestClearDone}
        confirmingClearDone={deleteConfirm.confirmingClearDone}
        onDismissClearConfirm={deleteConfirm.cancelClearConfirm}
      />
      {pageMode === "today" && tasks}
      {isReview && (reviewNote?.hasNote ? (
        <div className="todo-island__review-body">
          {shown.length > 0 && tasks}
          <div className="todo-island__review-note" role="region" aria-label={t.todoIsland.archiveNoteTitle}>
            <div className="todo-island__section-label">{t.todoIsland.archiveNoteTitle}</div>
            {reviewNote.body && <div className="todo-island__review-note-body">{reviewNote.body}</div>}
            <TodoNoteImages text={selectedArchive?.dailyNote} />
          </div>
        </div>
      ) : tasks)}
      {pageMode === "daily" && (
        props.notes !== undefined && props.onCreateNote && props.onUpdateNote && props.onTogglePinNote && props.onDeleteNote ? (
          <TodoIslandNotes
            notes={props.notes}
            onCreateNote={props.onCreateNote}
            onUpdateNote={props.onUpdateNote}
            onUpdateNoteTitle={props.onUpdateNoteTitle}
            onTogglePinNote={props.onTogglePinNote}
            onDeleteNote={props.onDeleteNote}
            onRemoveNoteImage={props.onRemoveNoteImage}
          />
        ) : (
          <div
            className={dailyUpload.dragOver ? "todo-island__daily todo-island__daily--drop" : "todo-island__daily"}
            {...dailyUpload.dragProps}
          >
            <textarea
              className="todo-island__note"
              value={props.dailyNote}
              placeholder={t.todoIsland.notePlaceholder}
              aria-label={t.notebook.dailyNoteLabel}
              spellCheck={false}
              onChange={(event) => props.onDailyNoteChange(event.currentTarget.value)}
              onPaste={dailyUpload.handlePaste}
            />
            <TodoNoteImages
              text={props.dailyNote}
              reading={dailyUpload.reading}
              error={dailyUpload.error}
              onRemove={(path) => {
                if (props.onRemoveDailyNoteImage) {
                  props.onRemoveDailyNoteImage(path);
                } else {
                  props.onDailyNoteChange(removeNoteImageTag(props.dailyNote, path));
                }
              }}
            />
          </div>
        )
      )}
      {pageMode === "upcoming" && <ScheduledTodoList todos={props.scheduledTodos} confirmDeleteId={deleteConfirm.confirmScheduledId} onDelete={deleteConfirm.requestDeleteScheduledTodo} onTag={props.onTagScheduledTodo} />}
      {pageMode === "archive" && <TodoIslandArchive archives={props.archives} todos={props.todos} currentDate={props.currentDate} showWeekSummary={prefs.showWeekSummary} onSelect={props.onSelectArchive} />}
      <TodoDataNotice />
    </section>
  );
}
