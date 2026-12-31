import { useEffect, useRef, useState, type PointerEvent as ReactPointerEvent } from "react";
import { ArrowDown, ArrowUp, Pencil, Pin, Plus } from "lucide-react";
import { useTranslation } from "../../../i18n";
import "./TodoProjects.css";
import { isImeKey } from "../../../lib/imeKey";

export const INBOX = "";
const DRAG_THRESHOLD_PX = 6;

function ProjectRenameInput({
  initialValue,
  label,
  placeholder,
  className,
  onCommit,
  onCancel,
}: {
  initialValue: string;
  label: string;
  placeholder: string;
  className: string;
  onCommit: (nextValue: string) => void;
  onCancel: () => void;
}) {
  const inputRef = useRef<HTMLInputElement>(null);
  const doneRef = useRef(false);

  useEffect(() => {
    const input = inputRef.current;
    if (!input) return;
    input.focus();
    input.select();
  }, []);

  const finish = (commit: boolean, rawValue: string) => {
    if (doneRef.current) return;
    doneRef.current = true;
    if (commit) onCommit(rawValue);
    else onCancel();
  };

  return (
    <input
      ref={inputRef}
      className={className}
      defaultValue={initialValue}
      maxLength={20}
      placeholder={placeholder}
      aria-label={label}
      onPointerDown={(event) => event.stopPropagation()}
      onClick={(event) => event.stopPropagation()}
      onDoubleClick={(event) => event.stopPropagation()}
      onBlur={(event) => finish(true, event.currentTarget.value)}
      onKeyDown={(event) => {
        if (isImeKey(event)) return;
        if (event.key === "Escape") {
          event.preventDefault();
          event.stopPropagation();
          finish(false, "");
        } else if (event.key === "Enter") {
          event.preventDefault();
          event.stopPropagation();
          finish(true, event.currentTarget.value);
        }
      }}
    />
  );
}

export function TodoProjectFilter({
  projects,
  pinnedProjects,
  value,
  onChange,
  inbox = false,
  dragOverProject = null,
  onCreate,
  onRenameProject,
  onReorderProject,
}: {
  projects: readonly string[];
  pinnedProjects?: ReadonlySet<string>;
  value: string | null;
  onChange: (project: string | null) => void;
  inbox?: boolean;
  dragOverProject?: string | null;
  onCreate?: (name: string) => string | undefined;
  onRenameProject?: (oldName: string, newName: string) => string | undefined;
  onReorderProject?: (sourceName: string, targetName: string) => void;
}) {
  const text = useTranslation().todoIsland;
  const [naming, setNaming] = useState(false);
  const [renamingChip, setRenamingChip] = useState<string | null>(null);
  const [draggingChip, setDraggingChip] = useState<string | null>(null);
  const [dragOverChip, setDragOverChip] = useState<string | null>(null);
  const dragStartRef = useRef<{ name: string; x: number; y: number; active: boolean } | null>(null);
  const suppressClickRef = useRef(false);
  const suppressTimerRef = useRef<number | null>(null);

  const clearSuppressClick = () => {
    suppressClickRef.current = false;
    if (suppressTimerRef.current !== null) {
      window.clearTimeout(suppressTimerRef.current);
      suppressTimerRef.current = null;
    }
  };

  useEffect(() => () => {
    if (suppressTimerRef.current !== null) {
      window.clearTimeout(suppressTimerRef.current);
    }
  }, []);

  const chipAtPoint = (clientX: number, clientY: number) => {
    const element = document.elementFromPoint(clientX, clientY)?.closest("[data-todo-project-chip]");
    return element instanceof HTMLElement ? element.dataset.todoProjectChip ?? null : null;
  };

  const handleChipPointerDown = (event: ReactPointerEvent<HTMLButtonElement>, project: string) => {
    if (!onReorderProject || event.button !== 0 || renamingChip === project) return;
    clearSuppressClick();
    dragStartRef.current = { name: project, x: event.clientX, y: event.clientY, active: false };
  };

  const handleChipPointerMove = (event: ReactPointerEvent<HTMLButtonElement>) => {
    const state = dragStartRef.current;
    if (!state || !onReorderProject) return;
    if (!state.active) {
      if (Math.hypot(event.clientX - state.x, event.clientY - state.y) < DRAG_THRESHOLD_PX) return;
      state.active = true;
      try {
        event.currentTarget.setPointerCapture(event.pointerId);
      } catch {
        void 0;
      }
      setDraggingChip(state.name);
    }
    event.preventDefault();
    const target = chipAtPoint(event.clientX, event.clientY);
    setDragOverChip(target && target !== state.name ? target : null);
  };

  const endChipDrag = (event: ReactPointerEvent<HTMLButtonElement>, commit: boolean) => {
    const state = dragStartRef.current;
    dragStartRef.current = null;
    if (!state?.active) return;
    event.preventDefault();
    if (commit) {
      clearSuppressClick();
      suppressClickRef.current = true;
      suppressTimerRef.current = window.setTimeout(() => {
        suppressClickRef.current = false;
        suppressTimerRef.current = null;
      }, 0);
    }
    const target = commit ? chipAtPoint(event.clientX, event.clientY) || dragOverChip : null;
    if (commit && target && target !== state.name) {
      onReorderProject?.(state.name, target);
    }
    if (event.currentTarget.hasPointerCapture(event.pointerId)) {
      event.currentTarget.releasePointerCapture(event.pointerId);
    }
    setDraggingChip(null);
    setDragOverChip(null);
  };

  const chip = (project: string | null, label: string) => {
    const isNamedProject = project !== null && project !== INBOX;
    if (isNamedProject && renamingChip === project && onRenameProject) {
      return (
        <ProjectRenameInput
          key={`r:${project}`}
          initialValue={project}
          label={text.renameProject(project)}
          placeholder={text.renameProjectPlaceholder}
          className="todo-project-filter__chip todo-project-filter__name"
          onCommit={(nextValue) => {
            setRenamingChip(null);
            onRenameProject(project, nextValue);
          }}
          onCancel={() => setRenamingChip(null)}
        />
      );
    }
    const isDropTarget = project !== null && dragOverProject === project;
    const isPinned = isNamedProject && Boolean(pinnedProjects?.has(project));
    const isDraggableProject = isNamedProject && Boolean(onReorderProject);
    const isDragging = isDraggableProject && draggingChip === project;
    const isChipTarget = isDraggableProject && dragOverChip === project;
    const canRename = isNamedProject && Boolean(onRenameProject);
    const className = [
      "todo-project-filter__chip",
      isDropTarget ? "todo-project-filter__chip--drop" : "",
      isDragging ? "todo-project-filter__chip--dragging" : "",
      isChipTarget ? "todo-project-filter__chip--reorder-over" : "",
    ].filter(Boolean).join(" ");

    return (
      <button
        key={`p:${project ?? "*"}`}
        className={className}
        type="button"
        aria-pressed={value === project}
        data-todo-project-drop={project !== null ? project : undefined}
        data-todo-project-chip={isDraggableProject ? project : undefined}
        onPointerDown={isDraggableProject ? (event) => handleChipPointerDown(event, project) : undefined}
        onPointerMove={isDraggableProject ? handleChipPointerMove : undefined}
        onPointerUp={isDraggableProject ? (event) => endChipDrag(event, true) : undefined}
        onPointerCancel={isDraggableProject ? (event) => endChipDrag(event, false) : undefined}
        onDoubleClick={canRename ? () => {
          dragStartRef.current = null;
          setRenamingChip(project);
        } : undefined}
        onClick={() => {
          if (suppressClickRef.current) {
            clearSuppressClick();
            return;
          }
          onChange(project);
        }}
      >
        {isPinned && <Pin size={10} strokeWidth={2.2} className="todo-project-filter__pin" aria-hidden="true" />}
        <span className="todo-project-filter__label">{label}</span>
      </button>
    );
  };

  return (
    <div className="todo-project-filter" role="group" aria-label={text.projectFilter}>
      {chip(null, text.allProjects)}
      {inbox && chip(INBOX, text.noProject)}
      {projects.map((project) => chip(project, project))}
      {onCreate && (naming ? (
        <input
          className="todo-project-filter__chip todo-project-filter__name"
          autoFocus
          maxLength={20}
          placeholder={text.newProjectPlaceholder}
          aria-label={text.newProject}
          onBlur={() => setNaming(false)}
          onKeyDown={(event) => {
            if (event.key === "Escape") {
              event.stopPropagation();
              setNaming(false);
            }
            if (event.key !== "Enter" || isImeKey(event)) return;
            event.preventDefault();
            const name = onCreate(event.currentTarget.value);
            setNaming(false);
            if (name) onChange(name);
          }}
        />
      ) : (
        <button className="todo-project-filter__chip todo-project-filter__add" type="button" aria-label={text.newProject} title={text.newProject} onClick={() => setNaming(true)}>
          <Plus size={13} strokeWidth={2.2} aria-hidden="true" />
        </button>
      ))}
    </div>
  );
}

export function TodoProjectHeading({
  project,
  open,
  pinned = false,
  dragOver = false,
  canMoveUp = false,
  canMoveDown = false,
  onTogglePin,
  onRenameProject,
  onMoveUp,
  onMoveDown,
}: {
  project: string | null;
  open: number;
  pinned?: boolean;
  dragOver?: boolean;
  canMoveUp?: boolean;
  canMoveDown?: boolean;
  onTogglePin?: () => void;
  onRenameProject?: (newName: string) => string | undefined;
  onMoveUp?: () => void;
  onMoveDown?: () => void;
}) {
  const text = useTranslation().todoIsland;
  const [renaming, setRenaming] = useState(false);
  useEffect(() => {
    setRenaming(false);
  }, [project]);
  const name = project ?? text.noProject;
  const canRename = project !== null && Boolean(onRenameProject);
  const showActions = !renaming && project !== null && Boolean(canRename || onTogglePin || onMoveUp || onMoveDown);
  const className = [
    "todo-project-heading",
    pinned ? "todo-project-heading--pinned" : "",
    dragOver ? "todo-project-heading--drop" : "",
  ].filter(Boolean).join(" ");

  return (
    <div
      className={className}
      role="listitem"
      aria-label={text.projectCount(name, open)}
      data-todo-project-drop={project ?? INBOX}
    >
      {renaming && project !== null && onRenameProject ? (
        <ProjectRenameInput
          initialValue={project}
          label={text.renameProject(project)}
          placeholder={text.renameProjectPlaceholder}
          className="todo-project-heading__input"
          onCommit={(nextValue) => {
            setRenaming(false);
            onRenameProject(nextValue);
          }}
          onCancel={() => setRenaming(false)}
        />
      ) : (
        <span
          className={canRename ? "todo-project-heading__name todo-project-heading__name--editable" : "todo-project-heading__name"}
          onDoubleClick={canRename ? () => setRenaming(true) : undefined}
        >
          {name}
        </span>
      )}
      {!renaming && open > 0 && <span className="todo-project-heading__count" aria-hidden="true">{open}</span>}
      {showActions && (
        <span className="todo-project-heading__actions">
          {canRename && (
            <button
              className="todo-project-heading__action"
              type="button"
              aria-label={text.renameProject(name)}
              title={text.renameProject(name)}
              onClick={() => setRenaming(true)}
            >
              <Pencil size={12} strokeWidth={2} aria-hidden="true" />
            </button>
          )}
          {onMoveUp && (
            <button
              className="todo-project-heading__action"
              type="button"
              disabled={!canMoveUp}
              aria-label={text.moveProjectUp(name)}
              title={text.moveProjectUp(name)}
              onClick={onMoveUp}
            >
              <ArrowUp size={12} strokeWidth={2} aria-hidden="true" />
            </button>
          )}
          {onMoveDown && (
            <button
              className="todo-project-heading__action"
              type="button"
              disabled={!canMoveDown}
              aria-label={text.moveProjectDown(name)}
              title={text.moveProjectDown(name)}
              onClick={onMoveDown}
            >
              <ArrowDown size={12} strokeWidth={2} aria-hidden="true" />
            </button>
          )}
          {onTogglePin && (
            <button
              className={pinned ? "todo-project-heading__action todo-project-heading__pin--active" : "todo-project-heading__action"}
              type="button"
              aria-pressed={pinned}
              aria-label={pinned ? text.unpinProject(name) : text.pinProject(name)}
              title={pinned ? text.unpinProject(name) : text.pinProject(name)}
              onClick={onTogglePin}
            >
              <Pin size={12} strokeWidth={2} aria-hidden="true" />
            </button>
          )}
        </span>
      )}
    </div>
  );
}
