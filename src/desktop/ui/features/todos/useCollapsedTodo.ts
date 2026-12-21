import { useMemo } from "react";
import type { IslandSettings } from "../../lib/settings/types";
import { activeTodoTitle } from "./activeTodos.ts";
import { highestTodoAlertStage, resolveTodoAlertState } from "./stagedReminders.ts";
import { getLogicalTodoDate, todoElapsedLabel, type TodoReminderStage } from "./todoPrefs.ts";
import type { TodoItem } from "./types.ts";
import { useElapsedNow } from "./useElapsedNow";
import { useTodoAlertNow } from "./useTodoAlertClock";
import { useTodoPrefs } from "./useTodoPrefs";
import { useTodoRotation } from "./useTodoRotation";

export function useCollapsedTodo(
  todos: TodoItem[],
  activeTodoId: string | null,
  settings: Pick<IslandSettings, "rotateTodos" | "todoRotationSeconds" | "showIdleTodoCount">,
  isRotationPaused: boolean,
  currentDate?: string,
) {
  const [prefs] = useTodoPrefs();
  const effectiveDate = currentDate ?? getLogicalTodoDate(new Date(), prefs.dayStartHour);
  const { nowMs, includeTimed } = useTodoAlertNow(todos, effectiveDate, prefs, "boundary");

  const pendingTodoIds = useMemo(
    () => todos.filter((todo) => !todo.completed).map((todo) => todo.id),
    [todos],
  );
  const displayedTodoId = useTodoRotation(
    pendingTodoIds,
    activeTodoId,
    settings.rotateTodos,
    settings.todoRotationSeconds,
    isRotationPaused,
  );
  const displayedTodo = useMemo(
    () => todos.find((todo) => todo.id === displayedTodoId && !todo.completed) ?? null,
    [displayedTodoId, todos],
  );
  const now = useElapsedNow(prefs.showElapsed && typeof displayedTodo?.startedAt === "number");
  const collapsedTaskTitle = useMemo(() => {
    if (!displayedTodo) return null;
    const elapsed = todoElapsedLabel(displayedTodo.startedAt, now, prefs.showElapsed);
    const label = activeTodoTitle(displayedTodo);
    return elapsed ? `${label} · ${elapsed}` : label;
  }, [displayedTodo, now, prefs.showElapsed]);

  const titleAlertStage: TodoReminderStage | null = useMemo(() => {
    if (!displayedTodo) return null;
    return resolveTodoAlertState(displayedTodo, { today: effectiveDate, nowMs, prefs, includeTimed })?.stage ?? null;
  }, [displayedTodo, effectiveDate, includeTimed, nowMs, prefs]);

  const countAlertStage: TodoReminderStage | null = useMemo(
    () => highestTodoAlertStage(todos, { today: effectiveDate, nowMs, prefs, includeTimed }),
    [effectiveDate, includeTimed, nowMs, prefs, todos],
  );

  const pendingTodoCount = pendingTodoIds.length;
  const collapsedTodoCount = settings.showIdleTodoCount && !collapsedTaskTitle && pendingTodoCount > 0
    ? pendingTodoCount
    : null;
  const collapsedTaskKey = collapsedTaskTitle === null || !displayedTodo ? null : displayedTodo.id;
  return { collapsedTaskTitle, collapsedTaskKey, collapsedTodoCount, titleAlertStage, countAlertStage };
}
