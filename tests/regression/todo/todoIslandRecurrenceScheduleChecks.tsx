import { act, StrictMode, type CSSProperties } from "react";
import { createRoot } from "react-dom/client";
import { I18nProvider, LOCALE_STORAGE_KEY } from "../../../src/desktop/ui/i18n";
import { TodoIslandPage } from "../../../src/desktop/ui/features/todos/island/TodoIslandPage";
import {
  ACTIVE_TODO_STORAGE_KEY, DAILY_NOTE_STORAGE_KEY, SCHEDULED_TODOS_STORAGE_KEY,
  TODO_ARCHIVE_STORAGE_KEY, TODO_DATE_STORAGE_KEY, TODO_LAST_SAVED_SIGNATURE_STORAGE_KEY,
  TODO_NOTES_SEEDED_STORAGE_KEY, TODO_NOTES_STORAGE_KEY, TODOS_STORAGE_KEY,
} from "../../../src/desktop/ui/features/todos/storage";
import type { ScheduledTodo, TodoItem } from "../../../src/desktop/ui/features/todos/types";
import { useTodos } from "../../../src/desktop/ui/features/todos/useTodos";
import { getLocalDateString } from "../../../src/desktop/ui/utils/date";
import { click, scrollQuiet, settle } from "./todoIslandImageChecks";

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

const pressOutside = () =>
  act(async () => {
    document.body.dispatchEvent(new PointerEvent("pointerdown", { bubbles: true }));
  });

const ZH_DAYS = ["一", "二", "三", "四", "五", "六", "日"];
const EN_DAYS = ["Mon", "Tue", "Wed", "Thu", "Fri", "Sat", "Sun"];

const isoWeekday = (date: string) => {
  const day = new Date(`${date}T00:00:00`).getDay();
  return day === 0 ? 7 : day;
};

const shiftDays = (date: string, days: number) => {
  const next = new Date(`${date}T00:00:00`);
  next.setDate(next.getDate() + days);
  return getLocalDateString(next);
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
  const todayIso = isoWeekday(today);
  const tomorrowIso = (todayIso % 7) + 1;
  const yesterdayIso = ((todayIso + 5) % 7) + 1;
  const weekPair = [todayIso, tomorrowIso].sort((a, b) => a - b);
  const todayDay = Number(today.slice(8, 10));
  const rentDay = todayDay === 15 ? 16 : 15;
  const rentDate = getLocalDateString(new Date(Number(today.slice(0, 4)), Number(today.slice(5, 7)) - 1 + (todayDay < rentDay ? 0 : 1), rentDay));
  const renewalThisYear = `${today.slice(0, 4)}-11-19`;
  const renewalDate = today <= renewalThisYear ? renewalThisYear : `${Number(today.slice(0, 4)) + 1}-11-19`;
  seedTodoStorage(today, [
    { id: "rs-week", title: "写周报", completed: false, createdAt: 1 },
    { id: "rs-month", title: "交房租", completed: false, createdAt: 2 },
    { id: "rs-year", title: "域名续费", completed: false, createdAt: 3 },
    { id: "rs-daily", title: "晨读", completed: false, createdAt: 4, recurrence: { kind: "daily", remaining: 3 } },
  ]);

  let latestTodos: TodoItem[] = [];
  let latestScheduled: ScheduledTodo[] = [];
  const placed = (id: string) => {
    const onToday = latestTodos.find((item) => item.id === id);
    if (onToday) return { date: today, item: onToday as TodoItem | ScheduledTodo };
    const later = latestScheduled.find((item) => item.id === id);
    return later ? { date: later.date, item: later as TodoItem | ScheduledTodo } : null;
  };
  const scheduledTitled = (title: string) => latestScheduled.find((item) => item.title.endsWith(title));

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

  const host = document.createElement("div");
  host.style.cssText = "position: fixed; top: 16px; left: 16px; z-index: 930;";
  document.body.append(host);
  const root = createRoot(host);
  const schedulePanel = () => document.querySelector<HTMLElement>(".todo-date-calendar .todo-recurrence-panel");
  const hoverCard = () => document.querySelector<HTMLElement>(".island-hover-card");
  const hoverLines = () => [...document.querySelectorAll<HTMLElement>(".island-hover-card .island-hover-card__line")].map((el) => el.textContent);
  const openTagMenu = async (row: HTMLElement, expectedLabel?: string) => {
    await scrollQuiet();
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
    await act(async () => {
      setLocale("zh-CN");
      root.render(<StrictMode><I18nProvider key="zh-CN"><LiveHarness /></I18nProvider></StrictMode>);
    });

    const row = (id: string) => host.querySelector<HTMLElement>(`[data-todo-id='${id}']`)!;

    await openTagMenu(row("rs-week"), "每周重复");
    await clickMenuItem("每周重复");
    await settle(() => Boolean(schedulePanel()) && document.querySelectorAll(".row-menu").length === 0);
    const weekPanel = schedulePanel()!;
    const weekDialog = weekPanel.closest<HTMLElement>(".todo-date-calendar")!;
    const darkChipColor = getComputedStyle(weekPanel.querySelector<HTMLElement>(`[data-weekday='${yesterdayIso}']`)!).color;
    check(
      weekDialog.getAttribute("aria-label") === "循环节点与时间…"
        && weekDialog.scrollWidth <= weekDialog.clientWidth
        && weekPanel.querySelector("[data-time-slot='none']")?.getAttribute("aria-pressed") === "true",
      "点击每周重复立即弹出无溢出的周几与可选时间面板，时间默认选中「不设」",
    );
    await click(weekPanel.querySelector<HTMLElement>(`[data-weekday='${todayIso}']`));
    await click(weekPanel.querySelector<HTMLElement>(`[data-weekday='${tomorrowIso}']`));
    await click(weekPanel.querySelector<HTMLElement>("[data-time-slot='18:00']"));
    await click(weekPanel.querySelector<HTMLElement>(".todo-time-panel__set"));
    await settle(() => !schedulePanel());
    const updatedWeek = latestTodos.find((item) => item.id === "rs-week");
    check(
      updatedWeek?.title === "18:00 写周报"
        && JSON.stringify(updatedWeek.recurrence) === JSON.stringify({ kind: "weekly", weekdays: weekPair }),
      "每周多选今天和明天并选时间后同步更新标题前置时间与 weekdays 字段，今天符合节点所以待办留在今日列表",
    );

    const weekTagBtn = row("rs-week").querySelector<HTMLElement>(".todo-tag-button")!;
    await hover(weekTagBtn);
    await settle(() => Boolean(hoverCard()));
    check(
      hoverLines().join("|") === `每周${weekPair.map((day) => ZH_DAYS[day - 1]).join("、")}重复|时间：18:00`,
      "悬停已设周几节点与时间的标签图标准确显示周几列表与时间",
    );
    await leave(weekTagBtn);
    await settle(() => !hoverCard());

    await click(row("rs-week").querySelector<HTMLElement>(".todo-island-row__check"));
    const nextWeekly = scheduledTitled("写周报");
    check(
      latestScheduled.length === 1
        && nextWeekly?.title === "18:00 写周报"
        && nextWeekly.date === shiftDays(today, 1)
        && JSON.stringify(nextWeekly.recurrence) === JSON.stringify({ kind: "weekly", weekdays: weekPair }),
      "完成带周几节点的待办后生成明天的下次计划待办，保留时间与周几节点",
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
    await click(monthPanel.querySelector<HTMLElement>(`[data-month-day='${rentDay}']`));
    await pressOutside();
    await settle(() => !schedulePanel());
    const movedMonth = placed("rs-month");
    check(
      movedMonth?.date === rentDate
        && movedMonth.item.title === "交房租"
        && JSON.stringify(movedMonth.item.recurrence) === JSON.stringify({ kind: "monthly", monthDay: rentDay }),
      "选了每月几号不点「设定」、点面板外关闭也会保存节点，待办挪到最近的那一天且不带时间前缀",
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
    const movedYear = placed("rs-year");
    check(
      movedYear?.date === renewalDate
        && movedYear.item.title === "09:30 域名续费"
        && JSON.stringify(movedYear.item.recurrence) === JSON.stringify({ kind: "yearly", month: 11, monthDay: 19 }),
      "每年节点支持切换月份、选择日期与自定义提醒时间，并挪到最近的 11 月 19 日",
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
      "每天重复通过循环面板设置时间时保留已设定的剩余重复次数，没有节点时留在今日列表",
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
    const weeklyRow = () => [...host.querySelectorAll<HTMLElement>(".scheduled-list__item")].find((item) => item.textContent?.includes("写周报")) ?? null;
    await settle(() => weeklyRow() !== null);
    const enSummary = `Schedule (${weekPair.map((day) => EN_DAYS[day - 1]).join(", ")})…`;
    await openTagMenu(weeklyRow()!, enSummary);
    const enScheduleItem = findMenuItem(enSummary);
    const enSpan = enScheduleItem?.querySelector("span");
    check(Boolean(enSpan) && enSpan!.scrollWidth <= enSpan!.clientWidth + 1, "英文浅色窄岛下已安排列表菜单展示当前周几摘要且不溢出");
    await clickMenuItem(enSummary);
    await settle(() => Boolean(schedulePanel()));
    const enPanel = schedulePanel()!;
    const enDialog = enPanel.closest<HTMLElement>(".todo-date-calendar")!;
    const lightChipColor = getComputedStyle(enPanel.querySelector<HTMLElement>(`[data-weekday='${yesterdayIso}']`)!).color;
    const allChipsFit = [...enPanel.querySelectorAll<HTMLElement>("button")].every((btn) => btn.scrollWidth <= btn.clientWidth + 1);
    check(
      enDialog.getAttribute("aria-label") === "Schedule & time…"
        && enDialog.scrollWidth <= enDialog.clientWidth
        && lightChipColor !== darkChipColor
        && allChipsFit,
      "浅色主题英文循环面板文字颜色随主题切换且所有按钮文字均不截断不溢出",
    );
    await click(enPanel.querySelector<HTMLElement>(`[data-weekday='${todayIso}']`));
    await click(enPanel.querySelector<HTMLElement>(`[data-weekday='${tomorrowIso}']`));
    await click(enPanel.querySelector<HTMLElement>(`[data-weekday='${yesterdayIso}']`));
    await click(enPanel.querySelector<HTMLElement>("[data-time-slot='09:00']"));
    await click(enPanel.querySelector<HTMLElement>(".todo-time-panel__set"));
    await settle(() => !schedulePanel());
    const retagged = scheduledTitled("写周报");
    check(
      retagged?.title === "09:00 写周报"
        && retagged.date === shiftDays(today, 6)
        && JSON.stringify(retagged.recurrence) === JSON.stringify({ kind: "weekly", weekdays: [yesterdayIso] }),
      "已安排的待办改成别的周几时挪到原日期之后最近的那一天，并更新提醒时间",
    );

    const schedTagBtn = weeklyRow()!.querySelector<HTMLElement>(".todo-tag-button")!;
    await hover(schedTagBtn);
    await settle(() => Boolean(hoverCard()));
    check(
      hoverLines().join("|") === `Repeat weekly on ${EN_DAYS[yesterdayIso - 1]}|Time: 09:00` && hoverCard()!.scrollWidth <= hoverCard()!.clientWidth,
      "英文界面已安排列表悬停卡片展示循环节点与时间且不溢出",
    );
    await leave(schedTagBtn);
    await settle(() => !hoverCard());
  } finally {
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
