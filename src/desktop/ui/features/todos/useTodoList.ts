import { useCallback, useEffect, useMemo, useRef, useState, type SetStateAction } from "react";
import { adoptActiveTodo, isInProgress, latestStartedId, toggleStarted, toggleSubtaskStarted, withoutStart } from "./activeTodos.ts";
import { editLoss, editTodoNote, editTodoTitle, noteEditLoss, titleEditLoss } from "./editMerge.ts";
import { addTodoSubtask, creditFocus, deleteTodoSubtask, normalizeTodoNote, toggleTodoSubtask } from "./normalize.ts";
import { moveTodoToProject, reorderTodoItem, splitProjectPrefix } from "./project.ts";
import { isDateString } from "./schedule.ts";
import { createTodoId, loadActiveTodoId, loadTodos, saveActiveTodoId, saveTodos } from "./storage.ts";
import { keepSubtaskDraft, takeGoneSubtaskDrafts } from "./subtaskDrafts.ts";
import { withTags, type TodoTags } from "./tags.ts";
import { insertTodoItem, playTodoCompleteSound, type TodoInsertPosition } from "./todoPrefs.ts";
import { setTodoStoreNotice } from "./todoStore.ts";
import type { TodoItem, TodoPriority, TodoRecurrence } from "./types.ts";
import { useTodoFileField } from "./useTodoFileField";
import type { FocusCreditKind, FocusStopReason } from "./useTodoFocusTimer.ts";

export function useTodoList(
  onStartTodo: () => void,
  options: {
    completionSound?: boolean;
    insertPosition?: TodoInsertPosition;
    autoCompleteFromSubtasks?: boolean;
    onTodoStarted?: (id: string) => void;
    onTodoStopped?: (id: string, reason: FocusStopReason) => void;
    onTodoCompleted?: (todo: TodoItem) => void;
  } = {},
) {
  const {
    completionSound = true,
    insertPosition = "bottom",
    autoCompleteFromSubtasks = false,
    onTodoStarted,
    onTodoStopped,
    onTodoCompleted,
  } = options;
  const [todos, setTodos] = useState<TodoItem[]>(() => adoptActiveTodo(loadTodos(), loadActiveTodoId(), Date.now()));
  const [draftTodo, setDraftTodo] = useState("");
  const activeTodoId = useMemo(() => latestStartedId(todos), [todos]);
  const todosRef = useRef(todos);
  const earlierRef = useRef(todos);
  if (todosRef.current !== todos) earlierRef.current = todosRef.current;
  todosRef.current = todos;
  const findEdited = useCallback((id: string) => {
    const wanted = (todo: TodoItem) => todo.id === id;
    return [todosRef.current.find(wanted), earlierRef.current.find(wanted)] as const;
  }, []);
  const adoptOutsideActive = useCallback((value: SetStateAction<string | null>) => {
    if (typeof value === "function") return;
    setTodos((currentTodos) => adoptActiveTodo(currentTodos, value, Date.now()));
  }, []);
  useTodoFileField("todos", setTodos);
  useTodoFileField("activeTodoId", adoptOutsideActive);

  const insertItem = useCallback(
    (
      title: string,
      project?: string,
      priority?: TodoPriority,
      recurrence?: TodoRecurrence,
      extra?: { note?: string; deadline?: string; createdAt?: number },
    ) => {
      if (!title) return;
      const createdAt = typeof extra?.createdAt === "number" && Number.isFinite(extra.createdAt) ? extra.createdAt : Date.now();
      const item: TodoItem = {
        id: createTodoId(),
        title,
        completed: false,
        createdAt,
        ...(project ? { project } : {}),
        ...(priority ? { priority } : {}),
        ...(recurrence ? { recurrence } : {}),
        ...(isDateString(extra?.deadline) ? { deadline: extra.deadline } : {}),
        ...normalizeTodoNote(extra?.note),
      };
      setTodos((currentTodos) => insertTodoItem(currentTodos, item, insertPosition));
    },
    [insertPosition],
  );

  const addTodo = useCallback(
    (defaultProject?: string) => {
      const { title, project = typeof defaultProject === "string" ? defaultProject : undefined } = splitProjectPrefix(draftTodo);
      if (!title) return;
      insertItem(title, project);
      setDraftTodo("");
    },
    [draftTodo, insertItem],
  );

  const completeTodo = useCallback(
    (id: string) => {
      const target = todosRef.current.find((todo) => todo.id === id);
      if (!target || target.completed) return;
      if (completionSound) playTodoCompleteSound();
      onTodoCompleted?.(target);
      onTodoStopped?.(id, "completed");
      setTodos((currentTodos) =>
        currentTodos.map((todo) => (todo.id === id && !todo.completed ? withoutStart({ ...todo, completed: true }) : todo)),
      );
    },
    [completionSound, onTodoCompleted, onTodoStopped],
  );

  const toggleTodo = useCallback(
    (id: string) => {
      const target = todos.find((todo) => todo.id === id);
      if (target && !target.completed) {
        completeTodo(id);
        return;
      }
      setTodos((currentTodos) =>
        currentTodos.map((todo) => (todo.id === id ? withoutStart({ ...todo, completed: !todo.completed }) : todo)),
      );
    },
    [completeTodo, todos],
  );

  const tagTodo = useCallback((id: string, tags: TodoTags) => {
    setTodos((currentTodos) => currentTodos.map((todo) => (todo.id === id ? withTags(todo, tags) : todo)));
  }, []);

  const updateTodoTitle = useCallback((id: string, title: string, from?: string) => {
    const nextTitle = title.trim();
    if (!nextTitle) return;
    const loss = titleEditLoss(...findEdited(id), nextTitle, from);
    if (loss) setTodoStoreNotice(loss);
    setTodos((currentTodos) => currentTodos.map((todo) => (todo.id === id ? editTodoTitle(todo, nextTitle, from) : todo)));
  }, [findEdited]);

  const startTodo = useCallback(
    (id: string) => {
      const todo = todos.find((item) => item.id === id);
      if (!todo || todo.completed) return;
      const wasInProgress = isInProgress(todo);
      setTodos((currentTodos) => toggleStarted(currentTodos, id, Date.now()));
      if (wasInProgress) {
        onTodoStopped?.(id, "stopped");
      } else {
        onStartTodo();
        onTodoStarted?.(id);
      }
    },
    [onStartTodo, onTodoStarted, onTodoStopped, todos],
  );

  const startSubtask = useCallback(
    (todoId: string, subtaskId: string) => {
      const todo = todos.find((item) => item.id === todoId);
      const subtask = todo?.subtasks?.find((item) => item.id === subtaskId);
      if (!todo || todo.completed || !subtask || subtask.completed) return;
      const wasInProgress = isInProgress(todo);
      const wasActiveSubtask = wasInProgress && todo.activeSubtaskId === subtaskId;
      setTodos((currentTodos) => toggleSubtaskStarted(currentTodos, todoId, subtaskId, Date.now()));
      if (wasActiveSubtask) {
        onTodoStopped?.(todoId, "stopped");
      } else {
        if (wasInProgress) onTodoStopped?.(todoId, "stopped");
        onStartTodo();
        onTodoStarted?.(todoId);
      }
    },
    [onStartTodo, onTodoStarted, onTodoStopped, todos],
  );

  const addSubtask = useCallback((todoId: string, title: string) => {
    setTodos((currentTodos) => currentTodos.map((todo) => (todo.id === todoId ? addTodoSubtask(todo, title) : todo)));
  }, []);

  const toggleSubtask = useCallback(
    (todoId: string, subtaskId: string) => {
      const target = todos.find((todo) => todo.id === todoId);
      if (target) {
        const preview = toggleTodoSubtask(target, subtaskId, autoCompleteFromSubtasks);
        if (preview.autoCompleted) {
          if (completionSound) playTodoCompleteSound();
          onTodoCompleted?.(target);
          onTodoStopped?.(todoId, "completed");
        } else if (preview.stoppedActiveSubtask) {
          onTodoStopped?.(todoId, "completed");
        }
      }
      setTodos((currentTodos) =>
        currentTodos.map((todo) =>
          todo.id === todoId ? toggleTodoSubtask(todo, subtaskId, autoCompleteFromSubtasks).todo : todo,
        ),
      );
    },
    [autoCompleteFromSubtasks, completionSound, onTodoCompleted, onTodoStopped, todos],
  );

  const deleteSubtask = useCallback((todoId: string, subtaskId: string) => {
    const target = todosRef.current.find((todo) => todo.id === todoId);
    if (target && isInProgress(target) && target.activeSubtaskId === subtaskId) {
      onTodoStopped?.(todoId, "removed");
    }
    setTodos((currentTodos) => currentTodos.map((todo) => (todo.id === todoId ? deleteTodoSubtask(todo, subtaskId) : todo)));
  }, [onTodoStopped]);

  const updateNote = useCallback((todoId: string, note: string, from?: string) => {
    const loss = noteEditLoss(...findEdited(todoId), note, from);
    if (loss) setTodoStoreNotice(loss);
    setTodos((currentTodos) => currentTodos.map((todo) => (todo.id === todoId ? editTodoNote(todo, note, from) : todo)));
  }, [findEdited]);

  const addFocusMinutes = useCallback((todoId: string, minutes: number, kind: FocusCreditKind = "stopped") => {
    const now = Date.now();
    setTodos((currentTodos) => creditFocus(currentTodos, todoId, minutes, kind, now));
  }, []);

  const stopAllTodos = useCallback(() => {
    for (const todo of todosRef.current) if (isInProgress(todo)) onTodoStopped?.(todo.id, "removed");
    setTodos((currentTodos) => (currentTodos.some(isInProgress) ? currentTodos.map(withoutStart) : currentTodos));
  }, [onTodoStopped]);

  const deleteTodo = useCallback((id: string) => {
    onTodoStopped?.(id, "removed");
    keepSubtaskDraft(id, "");
    setTodos((currentTodos) => currentTodos.filter((todo) => todo.id !== id));
  }, [onTodoStopped]);

  const reorderTodo = useCallback((sourceId: string, targetId: string) => {
    if (sourceId === targetId) return;
    setTodos((currentTodos) => reorderTodoItem(currentTodos, sourceId, targetId));
  }, []);

  const moveTodoProject = useCallback((todoId: string, project: string | undefined) => {
    setTodos((currentTodos) => moveTodoToProject(currentTodos, todoId, project));
  }, []);

  useEffect(() => {
    for (const [id, text] of takeGoneSubtaskDrafts(todos)) {
      const loss = editLoss("todoGone", findEdited(id)[1]?.title ?? "", text.trim());
      if (loss) setTodoStoreNotice(loss);
    }
  }, [findEdited, todos]);
  useEffect(() => { saveTodos(todos); }, [todos]);
  useEffect(() => { saveActiveTodoId(activeTodoId); }, [activeTodoId]);

  return {
    todos, setTodos, draftTodo, setDraftTodo, activeTodoId, stopAllTodos,
    insertItem, addTodo, completeTodo, toggleTodo, updateTodoTitle, tagTodo, startTodo, startSubtask, deleteTodo, reorderTodo, moveTodoProject,
    addSubtask, toggleSubtask, deleteSubtask, updateNote, addFocusMinutes,
  };
}
