import { useCallback, useRef, useState, type PointerEvent as ReactPointerEvent } from "react";
import type { TodoItem } from "./types";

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

  const canDragTodos = canReorderTodos || (canMoveProject && Boolean(onMoveTodoProject));

  const startTodoDrag = useCallback(
    (event: ReactPointerEvent<HTMLButtonElement>, todoId: string) => {
      if (!canDragTodos || editingTodoId === todoId) {
        return;
      }

      event.preventDefault();
      try {
        event.currentTarget.setPointerCapture(event.pointerId);
      } catch {
        void 0;
      }
      draggedTodoIdRef.current = todoId;
      setDraggedTodoId(todoId);
      setDragOverTodoId(null);
      setDragOverProject(null);
    },
    [canDragTodos, editingTodoId],
  );

  const moveTodoDrag = useCallback(
    (event: ReactPointerEvent<HTMLButtonElement>) => {
      const activeId = draggedTodoIdRef.current;
      if (!activeId) {
        return;
      }

      event.preventDefault();
      const target = getDropTargetAtPoint(event.clientX, event.clientY);
      if (canReorderTodos && target.todoId && target.todoId !== activeId) {
        setDragOverTodoId(target.todoId);
        setDragOverProject(null);
      } else if (onMoveTodoProject && target.project !== null) {
        setDragOverTodoId(null);
        setDragOverProject(target.project);
      } else {
        setDragOverTodoId(null);
        setDragOverProject(null);
      }
    },
    [canReorderTodos, getDropTargetAtPoint, onMoveTodoProject],
  );

  const finishTodoDrag = useCallback(
    (event: ReactPointerEvent<HTMLButtonElement>) => {
      const activeId = draggedTodoIdRef.current;
      if (!activeId) {
        return;
      }

      event.preventDefault();
      const liveTarget = getDropTargetAtPoint(event.clientX, event.clientY);
      const hasLiveTarget = Boolean((canReorderTodos && liveTarget.todoId) || (onMoveTodoProject && liveTarget.project !== null));
      const targetTodoId = canReorderTodos ? (liveTarget.todoId ?? (hasLiveTarget ? null : dragOverTodoId)) : null;
      const targetProject = liveTarget.project !== null ? liveTarget.project : (hasLiveTarget ? null : dragOverProject);

      if (targetTodoId && targetTodoId !== activeId) {
        onReorderTodo(activeId, targetTodoId);
      } else if (onMoveTodoProject && targetProject !== null) {
        onMoveTodoProject(activeId, targetProject || undefined);
      }

      if (event.currentTarget.hasPointerCapture(event.pointerId)) {
        event.currentTarget.releasePointerCapture(event.pointerId);
      }

      draggedTodoIdRef.current = null;
      setDraggedTodoId(null);
      setDragOverTodoId(null);
      setDragOverProject(null);
    },
    [canReorderTodos, dragOverProject, dragOverTodoId, getDropTargetAtPoint, onMoveTodoProject, onReorderTodo],
  );

  const cancelTodoDrag = useCallback(() => {
    draggedTodoIdRef.current = null;
    setDraggedTodoId(null);
    setDragOverTodoId(null);
    setDragOverProject(null);
  }, []);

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
    moveTodoDrag,
    finishTodoDrag,
    cancelTodoDrag,
  };
}
