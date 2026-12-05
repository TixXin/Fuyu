import { useRef } from "react";
import { useTranslation } from "../../../i18n";
import { formatNoteImage } from "../noteImages.ts";
import { ScheduledTodoList } from "../ScheduledTodoList";
import { TodoDataNotice } from "../TodoDataNotice";
import type { TodoPageProps } from "../types";
import { useTodoImageUpload } from "../useTodoImageUpload";
import { useTodoPrefs } from "../useTodoPrefs";
import { TodoIslandArchive } from "./TodoIslandArchive";
import { TodoIslandHeader } from "./TodoIslandHeader";
import { TodoIslandTasks } from "./TodoIslandTasks";
import { TodoNoteImages } from "./TodoNoteImages";
import "../../../components/list/IslandList.css";
import "./TodoIslandPage.css";
import "./TodoIslandRow.css";

function removeDailyNoteImage(note: string, targetPath: string): string {
  const escaped = targetPath.replace(/[.*+?^${}()|[\]\\]/g, "\\$&");
  const pattern = new RegExp(`!\\[[^\\]\\n]*\\]\\(<${escaped}>\\)`, "g");
  return note
    .replace(/\r\n/g, "\n")
    .split("\n")
    .filter((line) => {
      const had = pattern.test(line);
      pattern.lastIndex = 0;
      if (!had) return true;
      return line.replace(pattern, "").trim().length > 0;
    })
    .map((line) => line.replace(pattern, " ").replace(/ {2,}/g, " ").trimEnd())
    .join("\n")
    .trimEnd();
}

export function TodoIslandPage(props: TodoPageProps) {
  const t = useTranslation();
  const [prefs] = useTodoPrefs();
  const { pageMode, todos, selectedArchive } = props;
  const isReview = pageMode === "review";
  const shown = isReview ? selectedArchive?.todos ?? [] : todos;
  const dailyNoteRef = useRef(props.dailyNote);
  dailyNoteRef.current = props.dailyNote;

  const dailyUpload = useTodoImageUpload({
    ocr: false,
    onImported: (items) => {
      const tags = items.map((item) => formatNoteImage(item.path, t.todoIsland.imageLabel)).filter(Boolean);
      if (tags.length === 0) return;
      const base = dailyNoteRef.current.trimEnd();
      props.onDailyNoteChange(base ? `${base}\n${tags.join("\n")}` : tags.join("\n"));
    },
  });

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
        onClearDone={() => todos.filter((todo) => todo.completed).forEach((todo) => props.onDeleteTodo(todo.id))}
      />
      {(pageMode === "today" || isReview) && (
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
          defaultProject={props.defaultProject}
          onCreateProject={props.canCreateProject ? props.onCreateProject : undefined}
          onToggleTodo={props.onToggleTodo}
          onUpdateTodo={props.onUpdateTodo}
          onTagTodo={props.onTagTodo}
          onStartTodo={props.onStartTodo}
          onDeleteTodo={props.onDeleteTodo}
          onReorderTodo={props.onReorderTodo}
          onAddSubtask={props.onAddSubtask}
          onToggleSubtask={props.onToggleSubtask}
          onDeleteSubtask={props.onDeleteSubtask}
          onUpdateTodoNote={props.onUpdateTodoNote}
        />
      )}
      {pageMode === "daily" && (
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
            onRemove={(path) => props.onDailyNoteChange(removeDailyNoteImage(props.dailyNote, path))}
          />
        </div>
      )}
      {pageMode === "upcoming" && <ScheduledTodoList todos={props.scheduledTodos} onDelete={props.onDeleteScheduledTodo} onTag={props.onTagScheduledTodo} />}
      {pageMode === "archive" && <TodoIslandArchive archives={props.archives} todos={props.todos} currentDate={props.currentDate} showWeekSummary={prefs.showWeekSummary} onSelect={props.onSelectArchive} />}
      <TodoDataNotice />
    </section>
  );
}
