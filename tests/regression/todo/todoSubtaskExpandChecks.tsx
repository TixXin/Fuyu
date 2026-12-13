import { act, StrictMode, useState, type CSSProperties } from "react";
import { createRoot } from "react-dom/client";
import { I18nProvider } from "../../../src/desktop/ui/i18n";
import { TodoIslandPage } from "../../../src/desktop/ui/features/todos/island/TodoIslandPage";
import { TODO_PREFS_STORAGE_KEY } from "../../../src/desktop/ui/features/todos/storage.ts";
import type { TodoItem, TodoPageProps } from "../../../src/desktop/ui/features/todos/types";
import { click, settle } from "./todoIslandImageChecks";

const noop = () => undefined;

export async function runTodoSubtaskExpandChecks({ check }: { check: (condition: unknown, label: string) => void }) {
  const previousPrefs = window.localStorage.getItem(TODO_PREFS_STORAGE_KEY);
  window.localStorage.removeItem(TODO_PREFS_STORAGE_KEY);

  function Harness() {
    const [todos, setTodos] = useState<TodoItem[]>([
      {
        id: "sub-open",
        title: "整理发版清单",
        completed: false,
        createdAt: 1,
        subtasks: [{ id: "s1", title: "核对版本号", completed: false }],
      },
      { id: "sub-empty", title: "补充文档", completed: false, createdAt: 2 },
      {
        id: "sub-done",
        title: "已完成的任务",
        completed: true,
        createdAt: 3,
        subtasks: [{ id: "s2", title: "归档日志", completed: true }],
      },
    ]);
    const props: TodoPageProps = {
      currentDate: "2026-12-12",
      todos,
      scheduledTodos: [],
      archives: [],
      dailyNote: "",
      activeTodoId: null,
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
      onStartTodo: noop,
      onDeleteTodo: noop,
      onReorderTodo: noop,
      onAddSubtask: (todoId, title) => {
        setTodos((current) =>
          current.map((item) =>
            item.id === todoId
              ? { ...item, subtasks: [...(item.subtasks ?? []), { id: `sub-${Date.now()}`, title, completed: false }] }
              : item,
          ),
        );
      },
      onToggleSubtask: noop,
      onDeleteSubtask: noop,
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
    await act(async () => {
      root.render(<StrictMode><I18nProvider><Harness /></I18nProvider></StrictMode>);
    });
    const rowOf = (id: string) => host.querySelector<HTMLElement>(`.todo-island-row[data-todo-id="${id}"]`)!;
    const hasSubtaskPanel = (id: string) => Boolean(rowOf(id)?.querySelector(".todo-island-row__details"));
    const findExpandToggle = () =>
      [...document.querySelectorAll<HTMLElement>(".row-menu__item")].find((item) => item.textContent?.includes("默认展开子任务")) ?? null;
    const openViewToggle = async () => {
      let scrolls = 0;
      const onScroll = () => { scrolls += 1; };
      document.addEventListener("scroll", onScroll, true);
      const quiet = async () => {
        let seen = -1;
        let stable = 0;
        await settle(() => {
          if (scrolls === seen) stable += 1;
          else {
            seen = scrolls;
            stable = 0;
          }
          return stable >= 2;
        });
      };
      try {
        const viewPill = host.querySelector<HTMLElement>(".todo-island__view-pill");
        for (let attempt = 0; attempt < 2 && !findExpandToggle(); attempt += 1) {
          if (viewPill?.getAttribute("aria-expanded") === "true") await click(viewPill);
          await quiet();
          await click(viewPill);
          await settle(() => Boolean(findExpandToggle()));
        }
        return findExpandToggle();
      } finally {
        document.removeEventListener("scroll", onScroll, true);
      }
    };

    check(!hasSubtaskPanel("sub-open"), "默认关闭「默认展开子任务」时，有子任务的待办保持折叠");

    const toggleOn = await openViewToggle();
    check(Boolean(toggleOn), "岛内视图菜单提供「默认展开子任务」开关");
    await click(toggleOn);
    await settle(() => hasSubtaskPanel("sub-open"));
    check(hasSubtaskPanel("sub-open") && rowOf("sub-open").textContent?.includes("核对版本号"), "开启默认展开子任务后，有子任务的未完成待办自动展开");
    check(!hasSubtaskPanel("sub-empty"), "无子任务的待办不自动展开");

    await click(rowOf("sub-open").querySelector<HTMLElement>('.todo-island-row__action[aria-expanded]'));
    await settle(() => !hasSubtaskPanel("sub-open"));
    check(!hasSubtaskPanel("sub-open"), "开启默认展开子任务后仍可单独手动折叠某条任务");

    await click(rowOf("sub-empty").querySelector<HTMLElement>('.todo-island-row__action[aria-expanded]'));
    await settle(() => hasSubtaskPanel("sub-empty"));
    const input = rowOf("sub-empty").querySelector<HTMLInputElement>(".todo-subtask-composer__input")!;
    await act(async () => {
      Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, "value")!.set!.call(input, "写使用说明");
      input.dispatchEvent(new Event("input", { bubbles: true }));
    });
    await act(async () => {
      input.dispatchEvent(new KeyboardEvent("keydown", { key: "Enter", bubbles: true, cancelable: true }));
    });
    await settle(() => rowOf("sub-empty").textContent?.includes("写使用说明") === true);
    check(hasSubtaskPanel("sub-empty"), "手动展开无子任务待办并新增第一条子任务后保持展开不回弹");

    const toggleOff = await openViewToggle();
    await click(toggleOff);
    await settle(() => !hasSubtaskPanel("sub-open") && !hasSubtaskPanel("sub-empty"));
    check(!hasSubtaskPanel("sub-open") && !hasSubtaskPanel("sub-empty"), "关闭「默认展开子任务」后全部待办恢复折叠");
  } finally {
    await act(async () => {
      root.unmount();
    });
    host.remove();
    if (previousPrefs === null) window.localStorage.removeItem(TODO_PREFS_STORAGE_KEY);
    else window.localStorage.setItem(TODO_PREFS_STORAGE_KEY, previousPrefs);
  }
}
