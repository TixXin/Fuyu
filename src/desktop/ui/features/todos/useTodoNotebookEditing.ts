import { useCallback, useEffect, useRef, useState, type PointerEvent as ReactPointerEvent } from "react";
import type { TodoItem } from "./types";

const DRAG_THRESHOLD_PX = 6;
const ROW_DRAG_IGNORE = ".todo-island-row__grip, .todo-island-row__check, .todo-island-row__actions, .todo-island-row__meta, .todo-tag-button, .todo-island-row__details, input, textarea, select, a";

type DragState = {
  todoId: string;
  pointerId: number;
  startX: number;
  startY: number;
  active: boolean;
  captureElement: HTMLElement | null;
};

type WindowDragHandlers = {
  move: (event: PointerEvent) => void;
  up: (event: PointerEvent) => void;
  cancel: (event: PointerEvent) => void;
};

export function useTodoNotebookEditing(
  isTodayMode: boolean,
  canReorderTodos: boolean,
  onUpdateTodo: (id: string, title: string, from?: string) => void,
  onReorderTodo: (sourceId: string, targetId: string) => void,
  onMoveTodoProject?: (todoId: string, project: string | undefined) => void,
  canMoveProject = false,
) {
  const [editingTodoId, setEditingTodoId] = useState<string | null>(null);
  const [todoTitleDraft, setTodoTitleDraft] = useState("");
  const titleFromRef = useRef("");
  const [draggedTodoId, setDraggedTodoId] = useState<string | null>(null);
  const [dragOverTodoId, setDragOverTodoId] = useState<string | null>(null);
  const [dragOverProject, setDragOverProject] = useState<string | null>(null);
  const draggedTodoIdRef = useRef<string | null>(null);
  const dragOverTodoIdRef = useRef<string | null>(null);
  const dragOverProjectRef = useRef<string | null>(null);
  const dragStateRef = useRef<DragState | null>(null);
  const windowListenersRef = useRef<WindowDragHandlers | null>(null);
  const suppressClickRef = useRef<{ todoId: string | null; timer: number | null }>({ todoId: null, timer: null });

  const canDragTodos = canReorderTodos || (canMoveProject && Boolean(onMoveTodoProject));
  const editingTodoIdRef = useRef(editingTodoId);
  const canReorderTodosRef = useRef(canReorderTodos);
  const canDragTodosRef = useRef(canDragTodos);
  const onReorderTodoRef = useRef(onReorderTodo);
  const onMoveTodoProjectRef = useRef(onMoveTodoProject);
  editingTodoIdRef.current = editingTodoId;
  canReorderTodosRef.current = canReorderTodos;
  canDragTodosRef.current = canDragTodos;
  onReorderTodoRef.current = onReorderTodo;
  onMoveTodoProjectRef.current = onMoveTodoProject;

  const clearSuppressClick = useCallback(() => {
    suppressClickRef.current.todoId = null;
    if (suppressClickRef.current.timer !== null) {
      window.clearTimeout(suppressClickRef.current.timer);
      suppressClickRef.current.timer = null;
    }
  }, []);

  const scheduleSuppressClick = useCallback((todoId: string) => {
    clearSuppressClick();
    suppressClickRef.current.todoId = todoId;
    suppressClickRef.current.timer = window.setTimeout(() => {
      suppressClickRef.current.todoId = null;
      suppressClickRef.current.timer = null;
    }, 0);
  }, [clearSuppressClick]);

  const consumeSuppressedTitleClick = useCallback((todoId: string) => {
    if (suppressClickRef.current.todoId !== todoId) return false;
    clearSuppressClick();
    return true;
  }, [clearSuppressClick]);

  const detachWindowListeners = useCallback(() => {
    const handlers = windowListenersRef.current;
    if (!handlers) return;
    window.removeEventListener("pointermove", handlers.move);
    window.removeEventListener("pointerup", handlers.up);
    window.removeEventListener("pointercancel", handlers.cancel);
    windowListenersRef.current = null;
  }, []);

  useEffect(() => () => {
    detachWindowListeners();
    clearSuppressClick();
  }, [clearSuppressClick, detachWindowListeners]);

  const startTodoTitleEdit = useCallback((todo: TodoItem) => {
    if (!isTodayMode) {
      return;
    }

    setEditingTodoId(todo.id);
    setTodoTitleDraft(todo.title);
    titleFromRef.current = todo.title;
  }, [isTodayMode]);

  const commitTodoTitleEdit = useCallback(() => {
    if (!editingTodoId) {
      return;
    }

    const nextTitle = todoTitleDraft.trim();

    if (nextTitle && nextTitle !== titleFromRef.current) {
      onUpdateTodo(editingTodoId, nextTitle, titleFromRef.current);
    }

    setEditingTodoId(null);
    setTodoTitleDraft("");
  }, [editingTodoId, onUpdateTodo, todoTitleDraft]);

  const cancelTodoTitleEdit = useCallback(() => {
    setEditingTodoId(null);
    setTodoTitleDraft("");
  }, []);

  const getDropTargetAtPoint = useCallback((clientX: number, clientY: number) => {
    const element = document.elementFromPoint(clientX, clientY);
    const todoElement = element?.closest("[data-todo-id]");
    if (todoElement instanceof HTMLElement && todoElement.dataset.todoId) {
      return { todoId: todoElement.dataset.todoId, project: null };
    }
    const projectElement = element?.closest("[data-todo-project-drop]");
    if (projectElement instanceof HTMLElement && projectElement.dataset.todoProjectDrop !== undefined) {
      return { todoId: null, project: projectElement.dataset.todoProjectDrop };
    }
    return { todoId: null, project: null };
  }, []);

  const updateDragTarget = useCallback((clientX: number, clientY: number, activeId: string) => {
    const target = getDropTargetAtPoint(clientX, clientY);
    if (canReorderTodosRef.current && target.todoId && target.todoId !== activeId) {
      dragOverTodoIdRef.current = target.todoId;
      dragOverProjectRef.current = null;
      setDragOverTodoId(target.todoId);
      setDragOverProject(null);
    } else if (onMoveTodoProjectRef.current && target.project !== null) {
      dragOverTodoIdRef.current = null;
      dragOverProjectRef.current = target.project;
      setDragOverTodoId(null);
      setDragOverProject(target.project);
    } else {
      dragOverTodoIdRef.current = null;
      dragOverProjectRef.current = null;
      setDragOverTodoId(null);
      setDragOverProject(null);
    }
  }, [getDropTargetAtPoint]);

  const commitDrop = useCallback((clientX: number, clientY: number, activeId: string) => {
    const liveTarget = getDropTargetAtPoint(clientX, clientY);
    const canReorderNow = canReorderTodosRef.current;
    const moveProjectNow = onMoveTodoProjectRef.current;
    const hasLiveTarget = Boolean((canReorderNow && liveTarget.todoId) || (moveProjectNow && liveTarget.project !== null));
    const targetTodoId = canReorderNow ? (liveTarget.todoId ?? (hasLiveTarget ? null : dragOverTodoIdRef.current)) : null;
    const targetProject = liveTarget.project !== null ? liveTarget.project : (hasLiveTarget ? null : dragOverProjectRef.current);

    if (targetTodoId && targetTodoId !== activeId) {
      onReorderTodoRef.current(activeId, targetTodoId);
    } else if (moveProjectNow && targetProject !== null) {
      moveProjectNow(activeId, targetProject || undefined);
    }
  }, [getDropTargetAtPoint]);

  const resetDrag = useCallback(() => {
    detachWindowListeners();
    const state = dragStateRef.current;
    dragStateRef.current = null;
    if (state?.captureElement) {
      try {
        if (state.captureElement.hasPointerCapture(state.pointerId)) {
          state.captureElement.releasePointerCapture(state.pointerId);
        }
      } catch {
        void 0;
      }
    }
    draggedTodoIdRef.current = null;
    dragOverTodoIdRef.current = null;
    dragOverProjectRef.current = null;
    setDraggedTodoId(null);
    setDragOverTodoId(null);
    setDragOverProject(null);
  }, [detachWindowListeners]);

  const attachWindowListeners = useCallback(() => {
    detachWindowListeners();
    const handlers: WindowDragHandlers = {
      move: (event) => {
        const state = dragStateRef.current;
        if (!state || event.pointerId !== state.pointerId) return;
        if (event.pointerType === "mouse" && event.buttons === 0) {
          resetDrag();
          return;
        }
        if (!state.active) {
          if (Math.hypot(event.clientX - state.startX, event.clientY - state.startY) < DRAG_THRESHOLD_PX) return;
          state.active = true;
          window.getSelection()?.removeAllRanges();
          draggedTodoIdRef.current = state.todoId;
          setDraggedTodoId(state.todoId);
        }
        event.preventDefault();
        updateDragTarget(event.clientX, event.clientY, state.todoId);
      },
      up: (event) => {
        const state = dragStateRef.current;
        if (!state || event.pointerId !== state.pointerId) return;
        if (!state.active) {
          resetDrag();
          return;
        }
        event.preventDefault();
        scheduleSuppressClick(state.todoId);
        commitDrop(event.clientX, event.clientY, state.todoId);
        resetDrag();
      },
      cancel: (event) => {
        const state = dragStateRef.current;
        if (!state || event.pointerId !== state.pointerId) return;
        resetDrag();
      },
    };
    windowListenersRef.current = handlers;
    window.addEventListener("pointermove", handlers.move);
    window.addEventListener("pointerup", handlers.up);
    window.addEventListener("pointercancel", handlers.cancel);
  }, [commitDrop, detachWindowListeners, resetDrag, scheduleSuppressClick, updateDragTarget]);

  const startTodoDrag = useCallback(
    (event: ReactPointerEvent<HTMLButtonElement>, todoId: string) => {
      if (!canDragTodos || editingTodoId === todoId || event.button !== 0) {
        return;
      }

      clearSuppressClick();
      event.stopPropagation();
      event.preventDefault();
      window.getSelection()?.removeAllRanges();
      let captureElement: HTMLElement | null = null;
      try {
        event.currentTarget.setPointerCapture(event.pointerId);
        captureElement = event.currentTarget;
      } catch {
        captureElement = null;
      }
      dragStateRef.current = {
        todoId,
        pointerId: event.pointerId,
        startX: event.clientX,
        startY: event.clientY,
        active: true,
        captureElement,
      };
      draggedTodoIdRef.current = todoId;
      dragOverTodoIdRef.current = null;
      dragOverProjectRef.current = null;
      setDraggedTodoId(todoId);
      setDragOverTodoId(null);
      setDragOverProject(null);
      if (!captureElement) attachWindowListeners();
    },
    [attachWindowListeners, canDragTodos, clearSuppressClick, editingTodoId],
  );

  const startTodoRowPointerDown = useCallback(
    (event: ReactPointerEvent<HTMLElement>, todoId: string) => {
      if (!canDragTodosRef.current || editingTodoIdRef.current === todoId || event.button !== 0) {
        return;
      }
      if (event.target instanceof Element && event.target.closest(ROW_DRAG_IGNORE)) {
        return;
      }

      clearSuppressClick();
      dragStateRef.current = {
        todoId,
        pointerId: event.pointerId,
        startX: event.clientX,
        startY: event.clientY,
        active: false,
        captureElement: null,
      };
      attachWindowListeners();
    },
    [attachWindowListeners, clearSuppressClick],
  );

  const moveTodoDrag = useCallback(
    (event: ReactPointerEvent<HTMLButtonElement>) => {
      const state = dragStateRef.current;
      if (!state || !state.active || event.pointerId !== state.pointerId) {
        return;
      }
      if (event.pointerType === "mouse" && event.buttons === 0) {
        resetDrag();
        return;
      }

      event.preventDefault();
      updateDragTarget(event.clientX, event.clientY, state.todoId);
    },
    [resetDrag, updateDragTarget],
  );

  const finishTodoDrag = useCallback(
    (event: ReactPointerEvent<HTMLButtonElement>) => {
      const state = dragStateRef.current;
      if (!state || !state.active || event.pointerId !== state.pointerId) {
        return;
      }

      event.preventDefault();
      commitDrop(event.clientX, event.clientY, state.todoId);
      resetDrag();
    },
    [commitDrop, resetDrag],
  );

  const cancelTodoDrag = useCallback(() => {
    resetDrag();
  }, [resetDrag]);

  return {
    editingTodoId,
    todoTitleDraft,
    setTodoTitleDraft,
    draggedTodoId,
    dragOverTodoId,
    dragOverProject,
    startTodoTitleEdit,
    commitTodoTitleEdit,
    cancelTodoTitleEdit,
    startTodoDrag,
    startTodoRowPointerDown,
    consumeSuppressedTitleClick,
    moveTodoDrag,
    finishTodoDrag,
    cancelTodoDrag,
  };
}
