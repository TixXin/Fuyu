import { act, StrictMode, useState, type CSSProperties } from "react";
import { createRoot } from "react-dom/client";
import { I18nProvider, LOCALE_STORAGE_KEY } from "../../../src/desktop/ui/i18n";
import { TodoIslandPage } from "../../../src/desktop/ui/features/todos/island/TodoIslandPage";
import type { ScheduledTodo, TodoItem, TodoPageMode, TodoPageProps } from "../../../src/desktop/ui/features/todos/types";
import { click, settle } from "./todoIslandImageChecks";

const noop = () => undefined;
const findMenuItem = (label: string) =>
  [...document.querySelectorAll<HTMLElement>(".row-menu__item")].find((item) => item.textContent?.includes(label)) ?? null;

const setLocale = (locale: string | null) => {
  if (locale === null) window.localStorage.removeItem(LOCALE_STORAGE_KEY);
  else window.localStorage.setItem(LOCALE_STORAGE_KEY, locale);
  window.dispatchEvent(new StorageEvent("storage", { key: LOCALE_STORAGE_KEY, newValue: locale, storageArea: window.localStorage }));
};

const pointerPress = async (target: Element) => {
  const rect = target.getBoundingClientRect();
  const init = { bubbles: true, cancelable: true, composed: true, view: window, clientX: Math.round(rect.left + rect.width / 2), clientY: Math.round(rect.top + rect.height / 2), button: 0 };
  await act(async () => {
    target.dispatchEvent(new PointerEvent("pointerdown", { ...init, buttons: 1, pointerId: 1, pointerType: "mouse", isPrimary: true }));
    target.dispatchEvent(new MouseEvent("mousedown", { ...init, buttons: 1 }));
    target.dispatchEvent(new PointerEvent("pointerup", { ...init, buttons: 0, pointerId: 1, pointerType: "mouse", isPrimary: true }));
    target.dispatchEvent(new MouseEvent("mouseup", { ...init, buttons: 0 }));
    target.dispatchEvent(new MouseEvent("click", { ...init, buttons: 0, detail: 1 }));
  });
};

const pressEscape = (target: EventTarget = document.activeElement ?? document.body) =>
  act(async () => {
    target.dispatchEvent(new KeyboardEvent("keydown", { key: "Escape", bubbles: true, cancelable: true }));
  });

export async function runTodoIslandDeleteConfirmChecks({ check }: { check: (condition: unknown, label: string) => void }) {
  const previousLocale = window.localStorage.getItem(LOCALE_STORAGE_KEY);
  setLocale(null);
  let setExternalTodos: ((updater: (prev: TodoItem[]) => TodoItem[]) => void) | null = null;
  let latestTodos: TodoItem[] = [];
  let latestScheduled: ScheduledTodo[] = [];

  function StatefulHarness({ light = false, width = 360 }: { light?: boolean; width?: number }) {
    const [pageMode, setPageMode] = useState<TodoPageMode>("today");
    const [todos, setTodos] = useState<TodoItem[]>([
      { id: "d1", title: "核对季度财务报表", completed: false, createdAt: 1 },
      { id: "d2", title: "归档客户合同扫描件并同步给法务复核", completed: false, createdAt: 2 },
      { id: "d3", title: "寄出快递", completed: true, createdAt: 3 },
    ]);
    const [scheduledTodos, setScheduledTodos] = useState<ScheduledTodo[]>([
      { id: "s1", title: "续费云服务器与域名证书", date: "2026-11-12", createdAt: 1, deadline: "2026-11-15" },
      { id: "s2", title: "年度体检预约", date: "2026-11-12", createdAt: 2 },
    ]);
    setExternalTodos = setTodos;
    latestTodos = todos;
    latestScheduled = scheduledTodos;
    const pageProps: TodoPageProps = {
      todos, dailyNote: "", draft: "", activeTodoId: null, currentDate: "2026-11-09", pageMode,
      archives: [], selectedArchive: null, saveState: "idle", enableTodoReorder: false, scrollStartRows: 6, draftDate: null,
      scheduledTodos, onDraftChange: noop, onDraftDateChange: noop, onAddTodo: () => false, projects: [], canCreateProject: false,
      onCreateProject: () => undefined, onShowUpcoming: () => setPageMode("upcoming"),
      onDeleteScheduledTodo: (id) => setScheduledTodos((prev) => prev.filter((item) => item.id !== id)),
      onTagScheduledTodo: noop,
      onToggleTodo: (id) => setTodos((prev) => prev.map((item) => (item.id === id ? { ...item, completed: !item.completed } : item))),
      onUpdateTodo: noop, onTagTodo: noop, onStartTodo: noop,
      onDeleteTodo: (id) => setTodos((prev) => prev.filter((item) => item.id !== id)),
      onReorderTodo: noop, onSaveToday: noop, onShowArchive: () => setPageMode("archive"),
      onShowDaily: () => setPageMode("daily"), onShowToday: () => setPageMode("today"),
      onDailyNoteChange: noop, onSelectArchive: noop,
    };
    return (
      <div
        className={light ? "frame frame--light island island-light" : "frame island"}
        style={{ width, height: 320, "--island-ink-rgb": light ? "24, 24, 30" : "241, 240, 246", "--island-background-color": light ? "#f2f2f5" : "#000000" } as CSSProperties}
      >
        <div className="island__surface" style={{ height: "100%" }}><TodoIslandPage {...pageProps} /></div>
      </div>
    );
  }

  const host = document.createElement("div");
  document.body.append(host);
  const root = createRoot(host);
  const deleteBtnOf = (id: string) => host.querySelector<HTMLButtonElement>(`[data-todo-id='${id}'] .todo-island-row__action--delete`)!;
  const confirmControls = () => [...document.querySelectorAll<HTMLElement>("[data-confirm-control='true']")];
  const tabOf = (text: string) => [...host.querySelectorAll<HTMLElement>(".todo-island__tab")].find((tab) => tab.textContent?.includes(text))!;

  try {
    await act(async () => { root.render(<StrictMode><I18nProvider><StatefulHarness /></I18nProvider></StrictMode>); });

    const row1 = host.querySelector<HTMLElement>("[data-todo-id='d1']")!;
    await pointerPress(deleteBtnOf("d1"));
    const darkConfirmColor = getComputedStyle(deleteBtnOf("d1")).color;
    check(
      latestTodos.length === 3 && deleteBtnOf("d1").textContent === "确认删除" &&
        deleteBtnOf("d1").getAttribute("aria-label") === "确认删除：核对季度财务报表" &&
        getComputedStyle(deleteBtnOf("d1")).opacity === "1" && row1.offsetHeight === 32 &&
        deleteBtnOf("d1").scrollWidth <= deleteBtnOf("d1").clientWidth + 1 && confirmControls().length === 1,
      "今日待办首次点击删除原地变为「确认删除」且不触发删除、保持可见与 32px 行高",
    );

    await pointerPress(deleteBtnOf("d2"));
    check(latestTodos.length === 3 && deleteBtnOf("d1").textContent === "" && deleteBtnOf("d2").textContent === "确认删除" && confirmControls().length === 1, "同一时刻仅允许一项处于删除确认态，点击另一项删除时自动切换确认目标");

    await pressEscape(deleteBtnOf("d2"));
    check(latestTodos.length === 3 && deleteBtnOf("d2").textContent === "" && confirmControls().length === 0, "按 Esc 退出今日待办原位确认态且不删除待办");

    await pointerPress(deleteBtnOf("d1"));
    await pointerPress(host.querySelector<HTMLElement>("[data-todo-id='d2'] .todo-island-row__title")!);
    check(latestTodos.length === 3 && deleteBtnOf("d1").textContent === "" && confirmControls().length === 0, "点击行外取消今日待办原位确认态");

    await pointerPress(deleteBtnOf("d1"));
    await click(tabOf("笔记"));
    await click(tabOf("今天"));
    check(deleteBtnOf("d1").textContent === "" && confirmControls().length === 0, "切换页签后自动取消原位确认态");

    await pointerPress(deleteBtnOf("d1"));
    await act(async () => { setExternalTodos?.((prev) => prev.filter((item) => item.id !== "d1")); });
    await act(async () => { setExternalTodos?.((prev) => [{ id: "d1", title: "核对季度财务报表", completed: false, createdAt: 1 }, ...prev]); });
    check(deleteBtnOf("d1").textContent === "" && confirmControls().length === 0, "待确认项从列表消失后自动清理确认态，重新出现时不残留确认态");

    await pointerPress(deleteBtnOf("d1"));
    await pointerPress(deleteBtnOf("d1"));
    check(latestTodos.length === 2 && !host.querySelector("[data-todo-id='d1']") && confirmControls().length === 0, "今日待办第二次点击「确认删除」才真正移除该项");

    const moreBtn = () => host.querySelector<HTMLButtonElement>(".todo-island__header .island-list-icon-button[aria-haspopup='menu']")!;
    await pointerPress(deleteBtnOf("d2"));
    await pointerPress(moreBtn());
    await settle(() => document.querySelectorAll(".row-menu").length === 1);
    check(deleteBtnOf("d2").textContent === "", "打开顶栏更多菜单时行内确认态已自动退出");

    await click(findMenuItem("清除已完成（1 件）"));
    check(
      document.querySelectorAll(".row-menu").length === 1 && findMenuItem("确认清除（1 件）")?.getAttribute("data-confirm-control") === "true" && latestTodos.some((item) => item.id === "d3"),
      "顶栏「⋯ → 清除已完成」首次点击保持菜单打开并变为「确认清除」态，不立即删除",
    );

    await pressEscape();
    await settle(() => document.querySelectorAll(".row-menu").length === 0);
    await pointerPress(moreBtn());
    await settle(() => document.querySelectorAll(".row-menu").length === 1);
    check(Boolean(findMenuItem("清除已完成（1 件）")) && !findMenuItem("确认清除（1 件）"), "按 Esc 关闭菜单后重新打开时「清除已完成」不残留确认态");

    await click(findMenuItem("清除已完成（1 件）"));
    await click(findMenuItem("确认清除（1 件）"));
    await settle(() => document.querySelectorAll(".row-menu").length === 0);
    check(latestTodos.length === 1 && latestTodos[0].id === "d2", "顶栏「⋯ → 清除已完成」第二次点击后关闭菜单并真正清除已完成待办");

    setLocale("en");
    await act(async () => { root.render(<StrictMode><I18nProvider><StatefulHarness light width={260} /></I18nProvider></StrictMode>); });
    await click(tabOf("Upcoming"));
    const schedRows = () => [...host.querySelectorAll<HTMLElement>(".scheduled-list__item")];
    const schedDeleteBtn = (index: number) => schedRows()[index].querySelector<HTMLButtonElement>("button:not(.todo-tag-button)")!;

    await pointerPress(schedDeleteBtn(0));
    check(
      latestScheduled.length === 2 && schedDeleteBtn(0).textContent === "Confirm delete" &&
        schedDeleteBtn(0).getAttribute("aria-label") === "Confirm delete scheduled task: 续费云服务器与域名证书" &&
        getComputedStyle(schedDeleteBtn(0)).opacity === "1" && getComputedStyle(schedDeleteBtn(0)).color !== darkConfirmColor &&
        schedDeleteBtn(0).scrollWidth <= schedDeleteBtn(0).clientWidth + 1 && schedRows()[0].scrollWidth <= schedRows()[0].clientWidth + 1,
      "浅色主题英文窄窗口下已安排待办首次点击删除原地变为 Confirm delete，可见且不溢出裁切",
    );

    await pointerPress(schedDeleteBtn(1));
    check(latestScheduled.length === 2 && schedDeleteBtn(0).textContent === "" && schedDeleteBtn(1).textContent === "Confirm delete" && confirmControls().length === 1, "已安排列表同一时刻仅有一项处于确认态");

    await pressEscape(schedDeleteBtn(1));
    check(latestScheduled.length === 2 && schedDeleteBtn(1).textContent === "" && confirmControls().length === 0, "已安排列表按 Esc 取消原位确认态");

    await pointerPress(schedDeleteBtn(0));
    await pointerPress(schedDeleteBtn(0));
    check(latestScheduled.length === 1 && latestScheduled[0].id === "s2", "已安排列表第二次点击 Confirm delete 真正删除待办");
  } finally {
    await act(async () => {
      try { root.unmount(); } catch { void 0; }
      setLocale(previousLocale);
    });
    host.remove();
  }
}
