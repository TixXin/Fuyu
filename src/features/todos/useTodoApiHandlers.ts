import { useEffect, useMemo, useRef, type Dispatch, type SetStateAction } from "react";
import { runTodoApiCall, TODO_API_METHODS, type TodoApiResult, type TodoApiState } from "./apiCommands";
import { createTodoId } from "./storage";
import type { TodoTags } from "./tags";
import type { ScheduledTodo, TodoItem } from "./types";

export type TodoApiHandlers = Record<string, (params: unknown) => TodoApiResult>;

export function useTodoApiHandlers({
  date,
  todos,
  scheduledTodos,
  activeTodoId,
  dailyNote,
  archives,
  setTodos,
  setScheduledTodos,
  setDailyNote,
  scheduleTodo,
  onTodoCompleted,
}: TodoApiState & {
  setTodos: Dispatch<SetStateAction<TodoItem[]>>;
  setScheduledTodos: Dispatch<SetStateAction<ScheduledTodo[]>>;
  setDailyNote: Dispatch<SetStateAction<string>>;
  scheduleTodo: (
    title: string,
    date: string,
    project?: string,
    tags?: TodoTags,
    extra?: { note?: string; createdAt?: number; source?: string; externalId?: string },
  ) => ScheduledTodo;
  onTodoCompleted?: (todo: TodoItem) => void;
}): TodoApiHandlers {
  const state = useMemo(
    () => ({ date, todos, scheduledTodos, activeTodoId, dailyNote, archives }),
    [activeTodoId, archives, dailyNote, date, scheduledTodos, todos],
  );
  const stateRef = useRef(state);

  useEffect(() => {
    stateRef.current = state;
  }, [state]);

  return useMemo(
    () =>
      Object.fromEntries(
        TODO_API_METHODS.map((method) => [
          method,
          (params: unknown): TodoApiResult => {
            const { result, change } = runTodoApiCall(method, params, stateRef.current, {
              id: createTodoId(),
              now: Date.now(),
            });
            if (change?.todos) {
              setTodos(change.todos);
              stateRef.current = { ...stateRef.current, todos: change.todos };
            }
            if (change?.scheduledTodos) {
              setScheduledTodos(change.scheduledTodos);
              stateRef.current = { ...stateRef.current, scheduledTodos: change.scheduledTodos };
            }
            if (change?.completed) onTodoCompleted?.(change.completed);
            if (change?.dailyNote !== undefined) {
              setDailyNote(change.dailyNote);
              stateRef.current = { ...stateRef.current, dailyNote: change.dailyNote };
            }
            if (change?.schedule) {
              const tags = change.schedule.deadline ? { deadline: change.schedule.deadline } : undefined;
              const extra =
                change.schedule.note || change.schedule.source || change.schedule.externalId
                  ? {
                      ...(change.schedule.note ? { note: change.schedule.note } : {}),
                      ...(change.schedule.source ? { source: change.schedule.source } : {}),
                      ...(change.schedule.externalId ? { externalId: change.schedule.externalId } : {}),
                    }
                  : undefined;
              const todo = scheduleTodo(change.schedule.title, change.schedule.date, change.schedule.project, tags, extra);
              stateRef.current = {
                ...stateRef.current,
                scheduledTodos: [...stateRef.current.scheduledTodos, todo],
              };
              return { ok: true, data: todo };
            }
            return result;
          },
        ]),
      ),
    [onTodoCompleted, scheduleTodo, setDailyNote, setScheduledTodos, setTodos],
  );
}
