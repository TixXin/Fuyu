import { act, StrictMode, useState, type CSSProperties } from "react";
import { createRoot } from "react-dom/client";
import { I18nProvider } from "../../../src/desktop/ui/i18n";
import { latestStartedId, toggleStarted, toggleSubtaskStarted } from "../../../src/desktop/ui/features/todos/activeTodos.ts";
import { TodoIslandPage } from "../../../src/desktop/ui/features/todos/island/TodoIslandPage";
import { deleteTodoSubtask, toggleTodoSubtask } from "../../../src/desktop/ui/features/todos/normalize.ts";
import { TODO_PREFS_STORAGE_KEY } from "../../../src/desktop/ui/features/todos/storage.ts";
import type { TodoItem, TodoPageProps } from "../../../src/desktop/ui/features/todos/types";
import { click, settle } from "./todoIslandImageChecks";

const noop = () => undefined;

export async function runTodoSubtaskFocusChecks({ check }: { check: (condition: unknown, label: string) => void }) {
  const previousPrefs = window.localStorage.getItem(TODO_PREFS_STORAGE_KEY);
  window.localStorage.removeItem(TODO_PREFS_STORAGE_KEY);

  function Harness({ initialTodos }: { initialTodos: TodoItem[] }) {
    const [todos, setTodos] = useState<TodoItem[]>(initialTodos);
    const activeTodoId = latestStartedId(todos);
    const props: TodoPageProps = {
      currentDate: "2026-12-12",
      todos,
      scheduledTodos: [],
      archives: [],
      dailyNote: "",
      activeTodoId,
      draft: "",
      draftDate: null,
      pageMode: "today",
      selectedArchive: null,
      saveState: "idle",
      enableTodoReorder: false,
      scrollStartRows: 8,
      projects: [],
      canCreateProject: false,
      onCreateProject: () => undefined,
      onDraftChange: noop,
      onDraftDateChange: noop,
      onAddTodo: () => false,
      onDeleteScheduledTodo: noop,
      onTagScheduledTodo: noop,
      onToggleTodo: noop,
      onUpdateTodo: noop,
      onTagTodo: noop,
      onStartTodo: (id) => setTodos((current) => toggleStarted(current, id, Date.now())),
      onStartSubtask: (todoId, subtaskId) => setTodos((current) => toggleSubtaskStarted(current, todoId, subtaskId, Date.now())),
      onDeleteTodo: noop,
      onReorderTodo: noop,
      onAddSubtask: noop,
      onToggleSubtask: (todoId, subtaskId) =>
        setTodos((current) => current.map((item) => (item.id === todoId ? toggleTodoSubtask(item, subtaskId, false).todo : item))),
      onDeleteSubtask: (todoId, subtaskId) =>
        setTodos((current) => current.map((item) => (item.id === todoId ? deleteTodoSubtask(item, subtaskId) : item))),
      onUpdateTodoNote: noop,
      onDailyNoteChange: noop,
      onShowToday: noop,
      onShowDaily: noop,
      onShowUpcoming: noop,
      onShowArchive: noop,
      onSelectArchive: noop,
      onSaveToday: noop,
    };
    return (
      <div className="island__surface" style={{ position: "relative", width: 380, height: 320 } as CSSProperties}>
        <TodoIslandPage {...props} />
      </div>
    );
  }

  const host = document.createElement("div");
  document.body.append(host);
  const root = createRoot(host);
  try {
    const baseTodos: TodoItem[] = [
      {
        id: "focus-parent",
        title: "整理发版清单",
        completed: false,
        createdAt: 1,
        subtasks: [
          { id: "sf1", title: "核对版本号", completed: false },
          { id: "sf2", title: "检查回归页", completed: false },
          { id: "sf3", title: "已归档旧稿", completed: true },
        ],
      },
    ];
    await act(async () => {
      root.render(<StrictMode><I18nProvider><Harness initialTodos={baseTodos} /></I18nProvider></StrictMode>);
    });
    const row = () => host.querySelector<HTMLElement>('.todo-island-row[data-todo-id="focus-parent"]')!;
    const subRow = (id: string) => host.querySelector<HTMLElement>(`.todo-subtask[data-subtask-id="${id}"]`);

    await click(row().querySelector<HTMLElement>('.todo-island-row__action[aria-expanded]'));
    await settle(() => Boolean(subRow("sf1")));
    check(Boolean(subRow("sf1")?.querySelector(".todo-subtask__start")), "未完成子任务提供开始专注按钮");
    check(!subRow("sf3")?.querySelector(".todo-subtask__start"), "已完成子任务不显示开始专注按钮");

    await click(subRow("sf1")?.querySelector<HTMLElement>(".todo-subtask__start") ?? null);
    await settle(() => subRow("sf1")?.classList.contains("todo-subtask--active") === true);
    check(
      subRow("sf1")?.classList.contains("todo-subtask--active") &&
        Boolean(subRow("sf1")?.querySelector(".todo-subtask__stop")) &&
        row().classList.contains("todo-island-row--active"),
      "点击子任务开始按钮后，子任务与父待办同步进入进行中状态",
    );

    await click(subRow("sf2")?.querySelector<HTMLElement>(".todo-subtask__start") ?? null);
    await settle(() => subRow("sf2")?.classList.contains("todo-subtask--active") === true);
    check(
      subRow("sf2")?.classList.contains("todo-subtask--active") &&
        !subRow("sf1")?.classList.contains("todo-subtask--active") &&
        Boolean(subRow("sf1")?.querySelector(".todo-subtask__start")),
      "从同待办另一条子任务开始专注时自动切换活跃子任务",
    );

    await click(subRow("sf2")?.querySelector<HTMLElement>(".todo-subtask__check") ?? null);
    await settle(() => !row().classList.contains("todo-island-row--active"));
    check(!row().classList.contains("todo-island-row--active") && !subRow("sf2")?.querySelector(".todo-subtask__stop"), "勾选正在专注的子任务完成后自动结束专注");

    await click(subRow("sf1")?.querySelector<HTMLElement>(".todo-subtask__start") ?? null);
    await settle(() => subRow("sf1")?.classList.contains("todo-subtask--active") === true);
    await click(subRow("sf1")?.querySelector<HTMLElement>(".todo-subtask__delete") ?? null);
    await settle(() => !subRow("sf1"));
    check(!row().classList.contains("todo-island-row--active"), "删除正在专注的子任务后自动结束专注");

    const activeTodos: TodoItem[] = [
      {
        id: "focus-parent",
        title: "整理发版清单",
        completed: false,
        createdAt: 1,
        startedAt: Date.now(),
        activeSubtaskId: "sf1",
        subtasks: [{ id: "sf1", title: "核对版本号", completed: false }],
      },
    ];
    await act(async () => {
      root.render(<StrictMode><I18nProvider><Harness key="remount" initialTodos={activeTodos} /></I18nProvider></StrictMode>);
    });
    check(
      Boolean(row().querySelector(".todo-island-row__details")) && subRow("sf1")?.classList.contains("todo-subtask--active") === true,
      "重开岛屿时含活跃子任务的待办自动展开便于操作",
    );
    await click(subRow("sf1")?.querySelector<HTMLElement>(".todo-subtask__stop") ?? null);
    await settle(() => !row().classList.contains("todo-island-row--active"));
    check(Boolean(row().querySelector(".todo-island-row__details")) && !row().classList.contains("todo-island-row--active"), "点击子任务结束按钮后停止专注且子任务面板保持展开");
  } finally {
    await act(async () => {
      root.unmount();
    });
    host.remove();
    if (previousPrefs === null) window.localStorage.removeItem(TODO_PREFS_STORAGE_KEY);
    else window.localStorage.setItem(TODO_PREFS_STORAGE_KEY, previousPrefs);
  }
}
