import { act, StrictMode, type CSSProperties } from "react";
import { createRoot } from "react-dom/client";
import { I18nProvider, LOCALE_STORAGE_KEY } from "../../src/i18n";
import { TodoIslandPage } from "../../src/features/todos/island/TodoIslandPage";
import {
  ACTIVE_TODO_STORAGE_KEY, DAILY_NOTE_STORAGE_KEY, SCHEDULED_TODOS_STORAGE_KEY,
  TODO_ARCHIVE_STORAGE_KEY, TODO_DATE_STORAGE_KEY, TODO_LAST_SAVED_SIGNATURE_STORAGE_KEY,
  TODO_NOTES_SEEDED_STORAGE_KEY, TODO_NOTES_STORAGE_KEY, TODOS_STORAGE_KEY,
} from "../../src/features/todos/storage";
import type { ScheduledTodo, TodoItem } from "../../src/features/todos/types";
import { useTodos } from "../../src/features/todos/useTodos";
import { getLocalDateString } from "../../src/utils/date";
import { click, settle } from "./todoIslandImageChecks";

const STORAGE_KEYS = [
  TODO_DATE_STORAGE_KEY, TODOS_STORAGE_KEY, SCHEDULED_TODOS_STORAGE_KEY,
  TODO_ARCHIVE_STORAGE_KEY, DAILY_NOTE_STORAGE_KEY, TODO_NOTES_STORAGE_KEY,
  TODO_NOTES_SEEDED_STORAGE_KEY, ACTIVE_TODO_STORAGE_KEY, TODO_LAST_SAVED_SIGNATURE_STORAGE_KEY,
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

const seedTodoStorage = (date: string, todos: object[], scheduled: object[] = []) => {
  clearTodoStorage();
  window.localStorage.setItem(TODO_DATE_STORAGE_KEY, date);
  window.localStorage.setItem(TODOS_STORAGE_KEY, JSON.stringify(todos));
  window.localStorage.setItem(SCHEDULED_TODOS_STORAGE_KEY, JSON.stringify(scheduled));
  window.localStorage.setItem(TODO_ARCHIVE_STORAGE_KEY, "[]");
  window.localStorage.setItem(DAILY_NOTE_STORAGE_KEY, "");
};

const setInput = (input: HTMLInputElement, value: string) =>
  act(async () => {
    Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, "value")!.set!.call(input, value);
    input.dispatchEvent(new Event("input", { bubbles: true }));
  });

const hover = async (target: HTMLElement) => {
  const box = target.getBoundingClientRect();
  await act(async () => {
    target.dispatchEvent(new PointerEvent("pointerover", { bubbles: true, clientX: box.left + box.width / 2, clientY: box.top + box.height / 2 }));
  });
};

const leave = async (target: HTMLElement) => {
  await act(async () => {
    target.dispatchEvent(new PointerEvent("pointerout", { bubbles: true, relatedTarget: document.body }));
  });
};

export async function runTodoIslandRecurrenceScheduleChecks({ check }: { check: (condition: unknown, label: string) => void }) {
  const previousLocale = window.localStorage.getItem(LOCALE_STORAGE_KEY);
  const previousLang = document.documentElement.lang;
  const today = getLocalDateString();
  seedTodoStorage(today, [
    { id: "rs-week", title: "写周报", completed: false, createdAt: 1 },
    { id: "rs-month", title: "交房租", completed: false, createdAt: 2 },
    { id: "rs-year", title: "域名续费", completed: false, createdAt: 3 },
    { id: "rs-daily", title: "晨读", completed: false, createdAt: 4, recurrence: { kind: "daily", remaining: 3 } },
  ]);

  let latestTodos: TodoItem[] = [];
  let latestScheduled: ScheduledTodo[] = [];

  function LiveHarness({ light = false }: { light?: boolean }) {
    const state = useTodos({
      carryOverIncompleteTodos: true,
      projects: [],
      onProjectsChange: () => undefined,
      onStartTodo: () => undefined,
      onMissingSaveDirectory: () => undefined,
    });
    latestTodos = state.notebookProps.todos;
    latestScheduled = state.notebookProps.scheduledTodos;
    const ink = light ? "28, 27, 31" : "241, 240, 246";
    const fill = light ? "#f2f2f5" : "#1e1e24";
    return (
      <div
        className={light ? "stage island-light" : "stage"}
        style={{ "--island-background-color": fill } as CSSProperties}
      >
        <div
          className={light ? "frame frame--light island island-light" : "frame island"}
          style={{ width: 240, height: 260, "--island-ink-rgb": ink, "--island-background-color": fill, background: fill } as CSSProperties}
        >
          <div className="island__surface" style={{ height: "100%" }}>
            <TodoIslandPage {...state.notebookProps} enableTodoReorder={false} scrollStartRows={5} />
          </div>
        </div>
      </div>
    );
  }

  let scrolledTo = window.scrollY;
  const onScroll = () => {
    scrolledTo = window.scrollY;
  };
  document.addEventListener("scroll", onScroll, true);

  const waitFrames = () =>
    act(async () => {
      await new Promise<void>((resolve) => {
        window.requestAnimationFrame(() => {
          window.requestAnimationFrame(() => resolve());
        });
      });
    });

  const flushScroll = async () => {
    void document.documentElement.offsetHeight;
    await waitFrames();
    await settle(() => scrolledTo === window.scrollY);
  };

  const host = document.createElement("div");
  host.style.cssText = "position: fixed; top: 16px; left: 16px; z-index: 930;";
  document.body.append(host);
  const root = createRoot(host);
  const schedulePanel = () => document.querySelector<HTMLElement>(".todo-date-calendar .todo-recurrence-panel");
  const hoverCard = () => document.querySelector<HTMLElement>(".island-hover-card");
  const hoverLines = () => [...document.querySelectorAll<HTMLElement>(".island-hover-card .island-hover-card__line")].map((el) => el.textContent);
  const openTagMenu = async (row: HTMLElement, expectedLabel?: string) => {
    await flushScroll();
    await click(row.querySelector<HTMLElement>(".todo-tag-button"));
    await settle(
      () =>
        document.querySelectorAll(".row-menu").length === 1
        && (expectedLabel === undefined || findMenuItem(expectedLabel) !== null),
    );
  };
  const clickMenuItem = async (label: string) => {
    const item = findMenuItem(label);
    if (!item) throw new Error(`未找到菜单项：${label}（当前打开菜单数 ${document.querySelectorAll(".row-menu").length}）`);
    await click(item);
  };

  try {
    window.scrollTo(0, 0);
    await flushScroll();
    await act(async () => {
      setLocale("zh-CN");
      root.render(<StrictMode><I18nProvider key="zh-CN"><LiveHarness /></I18nProvider></StrictMode>);
    });
    await flushScroll();

    const row = (id: string) => host.querySelector<HTMLElement>(`[data-todo-id='${id}']`)!;

    await openTagMenu(row("rs-week"), "每周重复");
    await clickMenuItem("每周重复");
    await settle(() => Boolean(schedulePanel()) && document.querySelectorAll(".row-menu").length === 0);
    const weekPanel = schedulePanel()!;
    const weekDialog = weekPanel.closest<HTMLElement>(".todo-date-calendar")!;
    const darkChipColor = getComputedStyle(weekPanel.querySelector<HTMLElement>("[data-weekday='1']")!).color;
    check(
      weekDialog.getAttribute("aria-label") === "循环节点与时间…"
        && weekDialog.scrollWidth <= weekDialog.clientWidth
        && weekPanel.querySelector("[data-time-slot='none']")?.getAttribute("aria-pressed") === "true",
      "点击每周重复立即弹出无溢出的周几与可选时间面板，时间默认选中「不设」",
    );
    await click(weekPanel.querySelector<HTMLElement>("[data-weekday='1']"));
    await click(weekPanel.querySelector<HTMLElement>("[data-weekday='5']"));
    await click(weekPanel.querySelector<HTMLElement>("[data-time-slot='18:00']"));
    await click(weekPanel.querySelector<HTMLElement>(".todo-time-panel__set"));
    await settle(() => !schedulePanel());
    const updatedWeek = latestTodos.find((item) => item.id === "rs-week");
    check(
      updatedWeek?.title === "18:00 写周报"
        && JSON.stringify(updatedWeek.recurrence) === JSON.stringify({ kind: "weekly", weekdays: [1, 5] }),
      "每周多选周一、周五并选时间后同步更新标题前置时间与 weekdays 字段，待办留在今日列表",
    );

    const weekTagBtn = row("rs-week").querySelector<HTMLElement>(".todo-tag-button")!;
    await hover(weekTagBtn);
    await settle(() => Boolean(hoverCard()));
    check(hoverLines().join("|") === "每周一、五重复|时间：18:00", "悬停已设周几节点与时间的标签图标准确显示周几列表与时间");
    await leave(weekTagBtn);
    await settle(() => !hoverCard());

    await click(row("rs-week").querySelector<HTMLElement>(".todo-island-row__check"));
    check(
      latestScheduled.length === 1
        && latestScheduled[0].title === "18:00 写周报"
        && JSON.stringify(latestScheduled[0].recurrence) === JSON.stringify({ kind: "weekly", weekdays: [1, 5] }),
      "完成带周几节点的待办后生成的下次计划待办保留时间与周几节点",
    );

    await openTagMenu(row("rs-month"), "每月重复");
    await clickMenuItem("每月重复");
    await settle(() => Boolean(schedulePanel()));
    const monthPanel = schedulePanel()!;
    const monthDialog = monthPanel.closest<HTMLElement>(".todo-date-calendar")!;
    const islandBox = host.querySelector<HTMLElement>(".island")!.getBoundingClientRect();
    const monthBox = monthDialog.getBoundingClientRect();
    check(
      monthDialog.scrollWidth <= monthDialog.clientWidth
        && monthBox.top >= islandBox.top - 1
        && monthBox.bottom <= islandBox.bottom + 1,
      "240×260 窄岛下每月 31 天网格面板横向与纵向均不溢出岛边界",
    );
    await click(monthPanel.querySelector<HTMLElement>("[data-month-day='15']"));
    await click(monthPanel.querySelector<HTMLElement>(".todo-time-panel__set"));
    await settle(() => !schedulePanel());
    const updatedMonth = latestTodos.find((item) => item.id === "rs-month");
    check(
      updatedMonth?.title === "交房租"
        && JSON.stringify(updatedMonth.recurrence) === JSON.stringify({ kind: "monthly", monthDay: 15 }),
      "每月节点不选时间时保持无时间前缀，仅保存每月 15 日节点",
    );

    await openTagMenu(row("rs-year"), "每年重复");
    await clickMenuItem("每年重复");
    await settle(() => Boolean(schedulePanel()));
    const yearPanel = schedulePanel()!;
    await click(yearPanel.querySelector<HTMLElement>(".todo-recurrence-panel__month-toggle"));
    await click(yearPanel.querySelector<HTMLElement>("[data-month='11']"));
    await click(yearPanel.querySelector<HTMLElement>("[data-month-day='19']"));
    const yearTimeInput = yearPanel.querySelector<HTMLInputElement>("input[type=time]")!;
    await setInput(yearTimeInput, "09:30");
    await click(yearPanel.querySelector<HTMLElement>(".todo-time-panel__set"));
    await settle(() => !schedulePanel());
    const updatedYear = latestTodos.find((item) => item.id === "rs-year");
    check(
      updatedYear?.title === "09:30 域名续费"
        && JSON.stringify(updatedYear.recurrence) === JSON.stringify({ kind: "yearly", month: 11, monthDay: 19 }),
      "每年节点支持切换月份、选择日期与自定义提醒时间",
    );

    await openTagMenu(row("rs-daily"), "循环节点与时间…");
    check(Boolean(findMenuItem("循环节点与时间…")), "每天重复待办在重复分组中提供循环节点与时间入口");
    await clickMenuItem("循环节点与时间…");
    await settle(() => Boolean(schedulePanel()));
    await click(schedulePanel()!.querySelector<HTMLElement>("[data-time-slot='08:00']"));
    await click(schedulePanel()!.querySelector<HTMLElement>(".todo-time-panel__set"));
    await settle(() => !schedulePanel());
    check(
      latestTodos.find((item) => item.id === "rs-daily")?.title === "08:00 晨读"
        && latestTodos.find((item) => item.id === "rs-daily")?.recurrence?.remaining === 3,
      "每天重复通过循环面板设置时间时保留已设定的剩余重复次数",
    );
    await openTagMenu(row("rs-daily"), "循环节点（08:00）…");
    check(Boolean(findMenuItem("循环节点（08:00）…")), "每天重复设好时间后菜单摘要显示当前时间");
    await clickMenuItem("循环节点（08:00）…");
    await settle(() => Boolean(schedulePanel()));
    await click(schedulePanel()!.querySelector<HTMLElement>("[data-time-slot='none']"));
    await click(schedulePanel()!.querySelector<HTMLElement>(".todo-time-panel__set"));
    await settle(() => !schedulePanel());
    check(latestTodos.find((item) => item.id === "rs-daily")?.title === "晨读", "点击「不设」可清除重复待办的提醒时间");

    await act(async () => {
      setLocale("en");
      root.render(<StrictMode><I18nProvider key="en"><LiveHarness light /></I18nProvider></StrictMode>);
    });
    const upcomingTab = () => [...host.querySelectorAll<HTMLElement>(".todo-island__tab")].find((tab) => tab.textContent?.includes("Upcoming")) ?? null;
    await settle(() => upcomingTab() !== null);
    await click(upcomingTab());
    const scheduledRow = () => host.querySelector<HTMLElement>(".scheduled-list__item")!;
    await settle(() => Boolean(host.querySelector(".scheduled-list__item")));
    await openTagMenu(scheduledRow(), "Schedule (Mon, Fri)…");
    const enScheduleItem = findMenuItem("Schedule (Mon, Fri)…");
    const enSpan = enScheduleItem?.querySelector("span");
    check(Boolean(enSpan) && enSpan!.scrollWidth <= enSpan!.clientWidth + 1, "英文浅色窄岛下已安排列表菜单展示 Schedule (Mon, Fri)… 且不溢出");
    await clickMenuItem("Schedule (Mon, Fri)…");
    await settle(() => Boolean(schedulePanel()));
    const enPanel = schedulePanel()!;
    const enDialog = enPanel.closest<HTMLElement>(".todo-date-calendar")!;
    const lightChipColor = getComputedStyle(enPanel.querySelector<HTMLElement>("[data-weekday='3']")!).color;
    const allChipsFit = [...enPanel.querySelectorAll<HTMLElement>("button")].every((btn) => btn.scrollWidth <= btn.clientWidth + 1);
    check(
      enDialog.getAttribute("aria-label") === "Schedule & time…"
        && enDialog.scrollWidth <= enDialog.clientWidth
        && lightChipColor !== darkChipColor
        && allChipsFit,
      "浅色主题英文循环面板文字颜色随主题切换且所有按钮文字均不截断不溢出",
    );
    await click(enPanel.querySelector<HTMLElement>("[data-weekday='1']"));
    await click(enPanel.querySelector<HTMLElement>("[data-weekday='5']"));
    await click(enPanel.querySelector<HTMLElement>("[data-weekday='3']"));
    await click(enPanel.querySelector<HTMLElement>("[data-time-slot='09:00']"));
    await click(enPanel.querySelector<HTMLElement>(".todo-time-panel__set"));
    await settle(() => !schedulePanel());
    check(
      latestScheduled[0]?.title === "09:00 写周报"
        && JSON.stringify(latestScheduled[0]?.recurrence) === JSON.stringify({ kind: "weekly", weekdays: [3] }),
      "已安排列表同样支持修改循环节点与提醒时间",
    );

    const schedTagBtn = scheduledRow().querySelector<HTMLElement>(".todo-tag-button")!;
    await hover(schedTagBtn);
    await settle(() => Boolean(hoverCard()));
    check(
      hoverLines().join("|") === "Repeat weekly on Wed|Time: 09:00" && hoverCard()!.scrollWidth <= hoverCard()!.clientWidth,
      "英文界面已安排列表悬停卡片展示循环节点与时间且不溢出",
    );
    await leave(schedTagBtn);
    await settle(() => !hoverCard());
  } finally {
    document.removeEventListener("scroll", onScroll, true);
    try {
      await act(async () => {
        setLocale(previousLocale);
        root.unmount();
      });
    } catch { void 0; }
    document.documentElement.lang = previousLang || "zh-CN";
    host.remove();
    clearTodoStorage();
  }
}
