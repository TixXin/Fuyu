import { act, StrictMode, type CSSProperties } from "react";
import { createRoot } from "react-dom/client";
import { I18nProvider, LOCALE_STORAGE_KEY } from "../../../src/desktop/ui/i18n";
import { TodoIslandPage } from "../../../src/desktop/ui/features/todos/island/TodoIslandPage";
import { addDays } from "../../../src/desktop/ui/features/todos/schedule";
import {
  ACTIVE_TODO_STORAGE_KEY, DAILY_NOTE_STORAGE_KEY, SCHEDULED_TODOS_STORAGE_KEY,
  TODO_ARCHIVE_STORAGE_KEY, TODO_DATE_STORAGE_KEY, TODO_LAST_SAVED_SIGNATURE_STORAGE_KEY, TODOS_STORAGE_KEY,
} from "../../../src/desktop/ui/features/todos/storage";
import type { ScheduledTodo, TodoItem } from "../../../src/desktop/ui/features/todos/types";
import { useTodos } from "../../../src/desktop/ui/features/todos/useTodos";
import { getLocalDateString } from "../../../src/desktop/ui/utils/date";
import { click, scrollQuiet, settle } from "./todoIslandImageChecks";

const STORAGE_KEYS = [
  TODO_DATE_STORAGE_KEY, TODOS_STORAGE_KEY, SCHEDULED_TODOS_STORAGE_KEY,
  TODO_ARCHIVE_STORAGE_KEY, DAILY_NOTE_STORAGE_KEY, ACTIVE_TODO_STORAGE_KEY, TODO_LAST_SAVED_SIGNATURE_STORAGE_KEY,
];

const findMenuItem = (label: string) =>
  [...document.querySelectorAll<HTMLElement>(".row-menu__item")].find((item) => item.textContent?.includes(label)) ?? null;

const setLocale = (locale: string | null) => {
  if (locale === null) window.localStorage.removeItem(LOCALE_STORAGE_KEY);
  else window.localStorage.setItem(LOCALE_STORAGE_KEY, locale);
  window.dispatchEvent(new StorageEvent("storage", { key: LOCALE_STORAGE_KEY, newValue: locale, storageArea: window.localStorage }));
};

const clearTodoStorage = () => {
  for (const key of STORAGE_KEYS) window.localStorage.removeItem(key);
};

const seedTodoStorage = (date: string, todos: object[]) => {
  clearTodoStorage();
  window.localStorage.setItem(TODO_DATE_STORAGE_KEY, date);
  window.localStorage.setItem(TODOS_STORAGE_KEY, JSON.stringify(todos));
  window.localStorage.setItem(SCHEDULED_TODOS_STORAGE_KEY, "[]");
  window.localStorage.setItem(TODO_ARCHIVE_STORAGE_KEY, "[]");
  window.localStorage.setItem(DAILY_NOTE_STORAGE_KEY, "");
};

const setInput = (input: HTMLInputElement, value: string) =>
  act(async () => {
    Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, "value")!.set!.call(input, value);
    input.dispatchEvent(new Event("input", { bubbles: true }));
  });

export async function runTodoIslandRecurrenceCountChecks({ check }: { check: (condition: unknown, label: string) => void }) {
  const previousLocale = window.localStorage.getItem(LOCALE_STORAGE_KEY);
  const today = getLocalDateString();
  seedTodoStorage(today, [
    { id: "rc1", title: "喝中药", completed: false, createdAt: 1, recurrence: { kind: "daily", remaining: 3 } },
    { id: "last", title: "拆快递", completed: false, createdAt: 2, recurrence: { kind: "daily", remaining: 1 } },
  ]);

  let latestTodos: TodoItem[] = [];
  let latestScheduled: ScheduledTodo[] = [];
  let latestDate = "";

  function LiveHarness({ carryOver = true, light = false }: { carryOver?: boolean; light?: boolean }) {
    const state = useTodos({
      carryOverIncompleteTodos: carryOver, projects: [],
      onProjectsChange: () => undefined, onStartTodo: () => undefined, onMissingSaveDirectory: () => undefined,
    });
    latestTodos = state.notebookProps.todos;
    latestScheduled = state.notebookProps.scheduledTodos;
    latestDate = state.notebookProps.currentDate;
    return (
      <div
        className={light ? "frame frame--light island island-light" : "frame island"}
        style={{ width: 240, height: 260, "--island-ink-rgb": light ? "28, 27, 31" : "241, 240, 246" } as CSSProperties}
      >
        <div className="island__surface" style={{ height: "100%" }}>
          <TodoIslandPage {...state.notebookProps} enableTodoReorder={false} scrollStartRows={5} />
        </div>
      </div>
    );
  }

  const host = document.createElement("div");
  document.body.append(host);
  let activeRoot = createRoot(host);
  const countPanel = () => document.querySelector<HTMLElement>(".todo-date-calendar .todo-recurrence-count-panel");
  const openTagMenu = async (row: HTMLElement) => {
    await scrollQuiet();
    await click(row.querySelector<HTMLElement>(".todo-tag-button"));
    await settle(() => document.querySelectorAll(".row-menu").length === 1);
  };

  try {
    await act(async () => { activeRoot.render(<StrictMode><I18nProvider><LiveHarness /></I18nProvider></StrictMode>); });
    const row = () => host.querySelector<HTMLElement>("[data-todo-id='rc1']")!;
    const darkBadgeColor = getComputedStyle(row().querySelector(".todo-tag-repeat__count")!).color;
    check(row().querySelector(".todo-tag-repeat__count")?.textContent === "×3" && row().offsetHeight === 32, "设置重复次数的待办显示剩余次数标记且行高保持 32px");

    await openTagMenu(row());
    check(Boolean(findMenuItem("重复次数（剩 3 次）…")), "已设次数的重复待办菜单显示当前剩余次数");
    await click(findMenuItem("每周重复"));
    await settle(() => document.querySelectorAll(".row-menu").length === 0);

    await openTagMenu(row());
    const weeklyItem = findMenuItem("每周重复");
    check(weeklyItem?.getAttribute("role") === "menuitemradio" && weeklyItem.getAttribute("aria-checked") === "true" && !weeklyItem.hasAttribute("disabled") && Boolean(findMenuItem("重复次数（剩 3 次）…")), "切换重复频率时保留已设定的剩余次数");
    await click(findMenuItem("每天重复"));
    await settle(() => document.querySelectorAll(".row-menu").length === 0);

    await openTagMenu(row());
    await click(findMenuItem("重复次数（剩 3 次）…"));
    await settle(() => Boolean(countPanel()));
    const panel = countPanel()!;
    const dialog = panel.closest<HTMLElement>(".todo-date-calendar")!;
    check(dialog.getAttribute("aria-label") === "重复次数…" && dialog.scrollWidth <= dialog.clientWidth && panel.querySelector('[aria-pressed="true"]')?.textContent === "3 次", "重复次数面板无横向溢出并高亮当前次数");

    const numInput = panel.querySelector<HTMLInputElement>("input[type=number]")!;
    const setBtn = panel.querySelector<HTMLButtonElement>(".todo-time-panel__set")!;
    await setInput(numInput, "0");
    check(setBtn.disabled, "输入 0 次时禁用设定按钮");
    await setInput(numInput, "2");
    check(!setBtn.disabled, "输入合法正整数次数时启用设定按钮");
    await click(setBtn);
    await settle(() => !countPanel());
    check(row().querySelector(".todo-tag-repeat__count")?.textContent === "×2", "自定义重复次数提交后更新行内剩余次数");

    const checkBtn = (id: string) => host.querySelector<HTMLElement>(`[data-todo-id='${id}'] .todo-island-row__check`);
    await click(checkBtn("rc1"));
    await click(checkBtn("rc1"));
    await click(checkBtn("rc1"));
    await click(checkBtn("last"));
    check(latestScheduled.length === 1 && latestScheduled[0].title === "喝中药" && latestScheduled[0].date === addDays(today, 1) && latestScheduled[0].recurrence?.remaining === 1, "完成且反复勾选取消再勾不会重复扣次数，剩 1 次完成后不再生成下一条");

    setLocale("en");
    await act(async () => { activeRoot.render(<StrictMode><I18nProvider><LiveHarness light /></I18nProvider></StrictMode>); });
    await click([...host.querySelectorAll<HTMLElement>(".todo-island__tab")].find((tab) => tab.textContent?.includes("Upcoming"))!);
    const scheduledRow = host.querySelector<HTMLElement>(".scheduled-list__item")!;
    const lightBadgeColor = getComputedStyle(scheduledRow.querySelector(".todo-tag-repeat__count")!).color;
    check(scheduledRow.querySelector(".todo-tag-repeat__count")?.textContent === "×1" && lightBadgeColor !== darkBadgeColor && scheduledRow.scrollWidth <= scheduledRow.clientWidth + 1, "浅色主题英文窄窗口下已安排列表切换状态色正确展示剩余次数且不溢出");

    await openTagMenu(scheduledRow);
    const enItem = findMenuItem("Repeat count (1 left)…");
    const enLabel = enItem?.querySelector("span");
    check(Boolean(enLabel) && enLabel!.scrollWidth <= enLabel!.clientWidth + 1, "英文菜单展示 Repeat count (1 left)… 且不溢出");
    await click(enItem);
    await settle(() => Boolean(countPanel()));
    const enDialog = countPanel()!.closest<HTMLElement>(".todo-date-calendar")!;
    const chips = [...countPanel()!.querySelectorAll<HTMLElement>(".todo-time-panel__chip")];
    check(enDialog.getAttribute("aria-label") === "Repeat count…" && enDialog.scrollWidth <= enDialog.clientWidth && chips[0]?.textContent === "Unlimited" && chips.every((chip) => chip.scrollWidth <= chip.clientWidth + 1), "浅色主题英文重复次数面板按钮文字均不截断不溢出");
    await click(chips[0]);
    await settle(() => !countPanel());
    check(!host.querySelector(".scheduled-list__item .todo-tag-repeat__count"), "点 Unlimited 清除 remaining 恢复无限循环");

    await act(async () => { activeRoot.unmount(); });
    setLocale(previousLocale);
    seedTodoStorage(addDays(today, -1), [
      { id: "r_two", title: "晨跑", completed: false, createdAt: 1, recurrence: { kind: "daily", remaining: 2 } },
      { id: "r_one", title: "打卡", completed: false, createdAt: 2, recurrence: { kind: "daily", remaining: 1 } },
    ]);
    activeRoot = createRoot(host);
    await act(async () => { activeRoot.render(<StrictMode><I18nProvider><LiveHarness carryOver={false} /></I18nProvider></StrictMode>); });
    await settle(() => latestDate === today && latestTodos.length === 1);
    check(latestTodos.length === 1 && latestTodos[0].title === "晨跑" && latestTodos[0].recurrence?.remaining === 1 && latestScheduled.length === 0, "跨天未完成顺延推进时剩 2 次减为 1 次进入今日，剩 1 次减到 0 不再生成");
  } finally {
    try { await act(async () => { activeRoot.unmount(); }); } catch { void 0; }
    host.remove();
    clearTodoStorage();
    setLocale(previousLocale);
  }
}
