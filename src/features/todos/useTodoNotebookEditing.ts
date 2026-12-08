import { useCallback, useState, type PointerEvent as ReactPointerEvent } from "react";
import type { TodoItem } from "./types";

export function useTodoNotebookEditing(
  isTodayMode: boolean,
  canReorderTodos: boolean,
  onUpdateTodo: (id: string, title: string) => void,
  onReorderTodo: (sourceId: string, targetId: string) => void,
  onMoveTodoProject?: (todoId: string, project: string | undefined) => void,
) {
  const [editingTodoId, setEditingTodoId] = useState<string | null>(null);
  const [todoTitleDraft, setTodoTitleDraft] = useState("");
  const [draggedTodoId, setDraggedTodoId] = useState<string | null>(null);
  const [dragOverTodoId, setDragOverTodoId] = useState<string | null>(null);
  const [dragOverProject, setDragOverProject] = useState<string | null>(null);

  const startTodoTitleEdit = useCallback((todo: TodoItem) => {
    if (!isTodayMode) {
      return;
    }

    setEditingTodoId(todo.id);
    setTodoTitleDraft(todo.title);
  }, [isTodayMode]);

  const commitTodoTitleEdit = useCallback(() => {
    if (!editingTodoId) {
      return;
    }

    const nextTitle = todoTitleDraft.trim();

    if (nextTitle) {
      onUpdateTodo(editingTodoId, nextTitle);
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

  const startTodoDrag = useCallback(
    (event: ReactPointerEvent<HTMLButtonElement>, todoId: string) => {
      if (!canReorderTodos || editingTodoId === todoId) {
        return;
      }

      event.preventDefault();
      event.currentTarget.setPointerCapture(event.pointerId);
      setDraggedTodoId(todoId);
      setDragOverTodoId(null);
      setDragOverProject(null);
    },
    [canReorderTodos, editingTodoId],
  );

  const moveTodoDrag = useCallback(
    (event: ReactPointerEvent<HTMLButtonElement>) => {
      if (!draggedTodoId) {
        return;
      }

      event.preventDefault();
      const target = getDropTargetAtPoint(event.clientX, event.clientY);
      if (target.todoId && target.todoId !== draggedTodoId) {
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
    [draggedTodoId, getDropTargetAtPoint, onMoveTodoProject],
  );

  const finishTodoDrag = useCallback(
    (event: ReactPointerEvent<HTMLButtonElement>) => {
      if (!draggedTodoId) {
        return;
      }

      event.preventDefault();
      const liveTarget = getDropTargetAtPoint(event.clientX, event.clientY);
      const targetTodoId = dragOverTodoId || liveTarget.todoId;
      const targetProject = dragOverProject !== null ? dragOverProject : liveTarget.project;

      if (targetTodoId && targetTodoId !== draggedTodoId) {
        onReorderTodo(draggedTodoId, targetTodoId);
      } else if (onMoveTodoProject && targetProject !== null) {
        onMoveTodoProject(draggedTodoId, targetProject || undefined);
      }

      if (event.currentTarget.hasPointerCapture(event.pointerId)) {
        event.currentTarget.releasePointerCapture(event.pointerId);
      }

      setDraggedTodoId(null);
      setDragOverTodoId(null);
      setDragOverProject(null);
    },
    [dragOverProject, dragOverTodoId, draggedTodoId, getDropTargetAtPoint, onMoveTodoProject, onReorderTodo],
  );

  const cancelTodoDrag = useCallback(() => {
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
