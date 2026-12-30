import { useEffect, useRef, useState } from "react";
import { ChevronDown, ChevronRight, Sun } from "lucide-react";
import { useTranslation } from "../../../i18n";
import { activeSubtaskOf, isInProgress } from "../activeTodos";
import { composerTarget } from "../newTodoDefaults.ts";
import { groupByProject, projectsOf } from "../project";
import { resolveTodoAlertState } from "../stagedReminders.ts";
import type { TodoTags } from "../tags";
import { isTodoRowExpanded, sortTodos } from "../todoPrefs.ts";
import type { AddTodoOptions, TodoItem } from "../types";
import { useTodoAlertNow } from "../useTodoAlertClock";
import { useTodoNotebookEditing } from "../useTodoNotebookEditing";
import { useTodoPrefs } from "../useTodoPrefs";
import { TodoIslandComposer } from "./TodoIslandComposer";
import { INBOX, TodoProjectFilter, TodoProjectHeading } from "./TodoProjectFilter";
import { TodoIslandRow } from "./TodoIslandRow";

export function TodoIslandTasks({
  todos,
  editable,
  draft,
  draftDate,
  currentDate,
  activeTodoId,
  enableTodoReorder,
  scrollStartRows,
  onDraftChange,
  onDraftDateChange,
  onAddTodo,
  projects: savedProjects,
  pinnedProjects,
  defaultProject,
  onCreateProject,
  onRenameProject,
  onTogglePinProject,
  onReorderProject,
  onToggleTodo,
  onUpdateTodo,
  onTagTodo,
  onStartTodo,
  onDeleteTodo,
  confirmDeleteId = null,
  onCancelConfirmDelete,
  onReorderTodo,
  onMoveTodoProject,
  onAddSubtask,
  onStartSubtask,
  onToggleSubtask,
  onDeleteSubtask,
  onUpdateTodoNote,
}: {
  todos: TodoItem[];
  editable: boolean;
  draft: string;
  draftDate: string | null;
  currentDate: string;
  activeTodoId: string | null;
  enableTodoReorder: boolean;
  scrollStartRows: number;
  onDraftChange: (value: string) => void;
  onDraftDateChange: (date: string | null) => void;
  onAddTodo: (project?: string, options?: AddTodoOptions) => boolean;
  projects: readonly string[];
  pinnedProjects?: readonly string[];
  defaultProject?: string;
  onCreateProject?: (name: string) => string | undefined;
  onRenameProject?: (oldName: string, newName: string) => string | undefined;
  onTogglePinProject?: (name: string) => void;
  onReorderProject?: (sourceName: string, targetName: string) => void;
  onToggleTodo: (id: string) => void;
  onUpdateTodo: (id: string, title: string, from?: string) => void;
  onTagTodo: (id: string, tags: TodoTags) => void;
  onStartTodo: (id: string) => void;
  onDeleteTodo: (id: string) => void;
  confirmDeleteId?: string | null;
  onCancelConfirmDelete?: () => void;
  onReorderTodo: (sourceId: string, targetId: string) => void;
  onMoveTodoProject?: (todoId: string, project: string | undefined) => void;
  onAddSubtask?: (todoId: string, title: string) => void;
  onStartSubtask?: (todoId: string, subtaskId: string) => void;
  onToggleSubtask?: (todoId: string, subtaskId: string) => void;
  onDeleteSubtask?: (todoId: string, subtaskId: string) => void;
  onUpdateTodoNote?: (todoId: string, note: string, from?: string) => void;
}) {
  const t = useTranslation();
  const text = t.todoIsland;
  const [prefs] = useTodoPrefs();
  const { nowMs, includeTimed } = useTodoAlertNow(todos, currentDate, prefs, "minute");
  const deadlineApproachingDays =
    prefs.deadlineReminderEnabled && prefs.approachingAlertLevel !== "off" ? prefs.deadlineApproachingDays : 0;
  const projects = editable ? [...new Set([...savedProjects, ...projectsOf(todos)])] : projectsOf(todos);
  const canReorder = editable && enableTodoReorder && prefs.sortBy !== "createdDesc";
  const canMoveProject = editable && enableTodoReorder && projects.length > 0 && Boolean(onMoveTodoProject);
  const editing = useTodoNotebookEditing(editable, canReorder, onUpdateTodo, onReorderTodo, onMoveTodoProject, canMoveProject);
  const pinnedSet = new Set(pinnedProjects ?? []);
  const [doneFolded, setDoneFolded] = useState(false);
  const [expandOverrides, setExpandOverrides] = useState<ReadonlyMap<string, boolean>>(
    () => new Map(todos.filter((todo) => activeSubtaskOf(todo) !== null).map((todo) => [todo.id, true] as const)),
  );
  const prevExpandByDefaultRef = useRef(prefs.expandSubtasksByDefault);
  useEffect(() => {
    if (prevExpandByDefaultRef.current === prefs.expandSubtasksByDefault) return;
    prevExpandByDefaultRef.current = prefs.expandSubtasksByDefault;
    setExpandOverrides((current) => (current.size === 0 ? current : new Map()));
  }, [prefs.expandSubtasksByDefault]);
  const toggleExpand = (id: string) => {
    const todo = todos.find((item) => item.id === id);
    setExpandOverrides((current) => {
      const currentlyExpanded = todo ? isTodoRowExpanded(todo, prefs.expandSubtasksByDefault, current) : current.get(id) === true;
      const next = new Map(current);
      next.set(id, !currentlyExpanded);
      return next;
    });
  };
  const [pickedProject, setPickedProject] = useState<string | null>(null);
  const filter = (editable && pickedProject === INBOX) || (pickedProject && projects.includes(pickedProject)) ? pickedProject : null;
  const shown = filter === null ? todos : todos.filter((todo) => (todo.project ?? INBOX) === filter);
  const [pickedTarget, setPickedTarget] = useState<string | null>(null);
  const target = composerTarget({ picked: pickedTarget, filter, defaultProject, projects });
  const pickFilter = (project: string | null) => {
    setPickedProject(project);
    setPickedTarget(null);
  };
  const renameProject = onRenameProject
    ? (oldName: string, newName: string) => {
      const next = onRenameProject(oldName, newName);
      if (next && next !== oldName) {
        if (pickedProject === oldName) setPickedProject(next);
        if (pickedTarget === oldName) setPickedTarget(next);
      }
      return next;
    }
    : undefined;
  const grouped = projects.length > 0 && filter === null;
  const sorted = editable ? sortTodos(shown, prefs.sortBy) : shown;
  const open = !editable || prefs.doneDisplay === "inline" ? sorted : sorted.filter((todo) => !todo.completed);
  const done = editable && prefs.doneDisplay === "fold" ? sorted.filter((todo) => todo.completed) : [];
  const allHiddenDone = editable && prefs.doneDisplay === "hide" && todos.length > 0 && open.length === 0;
  const confirmVisible =
    !confirmDeleteId ||
    open.some((todo) => todo.id === confirmDeleteId) ||
    (!doneFolded && done.some((todo) => todo.id === confirmDeleteId));

  useEffect(() => {
    if (!confirmVisible) onCancelConfirmDelete?.();
  }, [confirmVisible, onCancelConfirmDelete]);

  const row = (todo: TodoItem, inGroup = false) => {
    const alertState = editable
      ? resolveTodoAlertState(todo, { today: currentDate, nowMs, prefs, includeTimed })
      : null;
    return (
      <TodoIslandRow
        key={todo.id}
        todo={todo}
        currentDate={currentDate}
        showProject={!inGroup && filter === null}
        showElapsed={prefs.showElapsed}
        showCarriedDays={prefs.showCarriedDays}
        alertState={alertState}
        deadlineApproachingDays={deadlineApproachingDays}
        editable={editable}
        isActive={editable && (todo.id === activeTodoId || isInProgress(todo)) && !todo.completed}
        canReorder={canReorder || canMoveProject}
        isDragging={editing.draggedTodoId === todo.id}
        isDragOver={editing.dragOverTodoId === todo.id}
        isEditing={editing.editingTodoId === todo.id}
        isExpanded={isTodoRowExpanded(todo, prefs.expandSubtasksByDefault, expandOverrides)}
        isConfirmingDelete={editable && confirmDeleteId === todo.id}
        titleDraft={editing.todoTitleDraft}
        onTitleDraftChange={editing.setTodoTitleDraft}
        onCommitEdit={editing.commitTodoTitleEdit}
        onCancelEdit={editing.cancelTodoTitleEdit}
        onStartEdit={editing.startTodoTitleEdit}
        onToggle={onToggleTodo}
        onStart={onStartTodo}
        onDelete={onDeleteTodo}
        onTag={onTagTodo}
        onToggleExpand={toggleExpand}
        onAddSubtask={onAddSubtask}
        onStartSubtask={onStartSubtask}
        onToggleSubtask={onToggleSubtask}
        onDeleteSubtask={onDeleteSubtask}
        onUpdateTodoNote={onUpdateTodoNote}
        onDragStart={editing.startTodoDrag}
        onRowPointerDown={editing.startTodoRowPointerDown}
        consumeSuppressedTitleClick={editing.consumeSuppressedTitleClick}
        onDragMove={editing.moveTodoDrag}
        onDragEnd={editing.finishTodoDrag}
        onDragCancel={editing.cancelTodoDrag}
      />
    );
  };

  return (
    <>
      {editable && (
        <TodoIslandComposer
          draft={draft}
          draftDate={draftDate}
          currentDate={currentDate}
          target={target}
          projects={projects}
          onDraftChange={onDraftChange}
          onDraftDateChange={onDraftDateChange}
          onPickTarget={setPickedTarget}
          onAddTodo={onAddTodo}
        />
      )}
      {(editable || projects.length > 0) && (
        <TodoProjectFilter
          projects={projects}
          pinnedProjects={pinnedSet}
          value={filter}
          onChange={pickFilter}
          inbox={editable}
          dragOverProject={editing.dragOverProject}
          onCreate={editable ? onCreateProject : undefined}
          onRenameProject={editable ? renameProject : undefined}
          onReorderProject={editable ? onReorderProject : undefined}
        />
      )}
      <div className={todos.length > scrollStartRows ? "todo-list todo-island__list todo-island__list--scroll" : "todo-list todo-island__list"} role="list">
        {todos.length === 0 || allHiddenDone ? (
          <div className="island-list-empty todo-island__empty">
            {editable && <span className="island-list-empty__icon" aria-hidden="true"><Sun size={22} strokeWidth={1.8} /></span>}
            <strong>{allHiddenDone ? text.allDoneTitle : editable ? text.emptyTitle : text.noArchiveTasks}</strong>
            {editable && <small>{allHiddenDone ? text.allDoneHint : text.emptyHint}</small>}
          </div>
        ) : (
          <>
            {grouped
              ? (() => {
                const groups = groupByProject(open, projects);
                const namedGroups = groups.filter((group): group is { project: string; todos: TodoItem[] } => group.project !== null);
                return groups.map((group) => {
                  const name = group.project;
                  const pinned = name !== null && pinnedSet.has(name);
                  const namedIndex = name !== null ? namedGroups.findIndex((item) => item.project === name) : -1;
                  const prevNamed = namedIndex > 0 ? namedGroups[namedIndex - 1].project : null;
                  const nextNamed = namedIndex >= 0 && namedIndex < namedGroups.length - 1 ? namedGroups[namedIndex + 1].project : null;
                  const canMoveUp = Boolean(editable && onReorderProject && name && prevNamed && pinnedSet.has(prevNamed) === pinned);
                  const canMoveDown = Boolean(editable && onReorderProject && name && nextNamed && pinnedSet.has(nextNamed) === pinned);
                  return [
                    <TodoProjectHeading
                      key={`project:${name ?? ""}`}
                      project={name}
                      open={editable ? group.todos.filter((todo) => !todo.completed).length : 0}
                      pinned={pinned}
                      dragOver={editing.dragOverProject === (name ?? INBOX)}
                      canMoveUp={canMoveUp}
                      canMoveDown={canMoveDown}
                      onTogglePin={editable && name && onTogglePinProject ? () => onTogglePinProject(name) : undefined}
                      onRenameProject={editable && name && renameProject ? (nextName) => renameProject(name, nextName) : undefined}
                      onMoveUp={editable && name && onReorderProject ? () => { if (prevNamed) onReorderProject(name, prevNamed); } : undefined}
                      onMoveDown={editable && name && onReorderProject ? () => { if (nextNamed) onReorderProject(name, nextNamed); } : undefined}
                    />,
                    ...group.todos.map((todo) => row(todo, true)),
                  ];
                });
              })()
              : open.map((todo) => row(todo))}
            {done.length > 0 && (
              <div className="todo-island__done-fold" role="listitem">
                <button type="button" aria-expanded={!doneFolded} onClick={() => setDoneFolded((folded) => !folded)}>
                  {doneFolded ? <ChevronRight size={12} strokeWidth={2.2} aria-hidden="true" /> : <ChevronDown size={12} strokeWidth={2.2} aria-hidden="true" />}
                  {text.doneSection(done.length)}
                </button>
              </div>
            )}
            {!doneFolded && done.map((todo) => row(todo))}
          </>
        )}
      </div>
    </>
  );
}
