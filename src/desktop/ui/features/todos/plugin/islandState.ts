import { createRunnerStore } from "../../plugin-kernel/runnerStore";
import type { TodoReminderStage } from "../todoPrefs.ts";
import type { useTodos } from "../useTodos";

type Todos = ReturnType<typeof useTodos>;

export type TodosIsland = Pick<Todos, "todos" | "activeTodoId" | "notebookProps" | "addTodoOn">;
export type TodoLine = {
  title: string | null;
  titleKey?: string | null;
  count: number | null;
  alertStage?: TodoReminderStage | null;
  countAlertStage?: TodoReminderStage | null;
};

export const todosIsland = createRunnerStore<TodosIsland | null>(null);
export const todoLine = createRunnerStore<TodoLine>({
  title: null,
  count: null,
  alertStage: null,
  countAlertStage: null,
});
