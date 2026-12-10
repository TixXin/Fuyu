import { act, StrictMode, type CSSProperties } from "react";
import { createRoot } from "react-dom/client";
import { TodoIslandPage } from "../../../src/desktop/ui/features/todos/island/TodoIslandPage";
import { TodoIslandRow } from "../../../src/desktop/ui/features/todos/island/TodoIslandRow";
import "../../../src/desktop/ui/features/todos/plugin/CollapsedTodoAlert.css";
import type { TodoItem, TodoPageProps } from "../../../src/desktop/ui/features/todos/types";
import { I18nProvider, LOCALE_STORAGE_KEY } from "../../../src/desktop/ui/i18n";
import { getLocalDateString } from "../../../src/desktop/ui/utils/date";

type CheckFn = (condition: unknown, label: string) => void;

const PREFS_KEY = "fuyu-todo-prefs";

export async function runTodoStagedReminderChecks({ check }: { check: CheckFn }) {
  const noop = () => undefined;
  const task = (id: string, title: string, extra: Partial<TodoItem> = {}): TodoItem => ({
    id,
    title,
    completed: false,
    createdAt: 0,
    ...extra,
  });

  const previousPrefs = localStorage.getItem(PREFS_KEY);
  const previousLocale = localStorage.getItem(LOCALE_STORAGE_KEY);
  const host = document.createElement("div");
  host.style.cssText = "position: fixed; top: 16px; left: 16px; z-index: 930;";
  document.body.append(host);
  const root = createRoot(host);

  const todos: TodoItem[] = [
    task("s-approaching", "核对合同附件", { deadline: "2026-11-12" }),
    task("s-due", "发送周会纪要", { deadline: "2026-11-09" }),
    task("s-overdue-pending", "报销差旅单", { deadline: "2026-11-08" }),
    task("s-overdue-active", "归档季度账单", { deadline: "2026-11-07" }),
    task("s-done", "已完成逾期项", { completed: true, deadline: "2026-11-01" }),
  ];

  const makeProps = (overrides: Partial<TodoPageProps> = {}): TodoPageProps => ({
    todos,
    dailyNote: "",
    draft: "",
    activeTodoId: null,
    currentDate: "2026-11-09",
    pageMode: "today",
    archives: [],
    selectedArchive: null,
    saveState: "idle",
    enableTodoReorder: false,
    scrollStartRows: 8,
    draftDate: null,
    scheduledTodos: [],
    onDraftChange: noop,
    onDraftDateChange: noop,
    onAddTodo: () => true,
    projects: [],
    canCreateProject: false,
    onCreateProject: () => undefined,
    onShowUpcoming: noop,
    onDeleteScheduledTodo: noop,
    onTagScheduledTodo: noop,
    onToggleTodo: noop,
    onUpdateTodo: noop,
    onTagTodo: noop,
    onStartTodo: noop,
    onDeleteTodo: noop,
    onReorderTodo: noop,
    onSaveToday: noop,
    onShowArchive: noop,
    onShowDaily: noop,
    onShowToday: noop,
    onDailyNoteChange: noop,
    onSelectArchive: noop,
    ...overrides,
  });

  const writePrefs = async (prefs: Record<string, unknown>) => {
    localStorage.setItem(PREFS_KEY, JSON.stringify(prefs));
    await act(async () => {
      window.dispatchEvent(new StorageEvent("storage", { key: PREFS_KEY, newValue: JSON.stringify(prefs) }));
    });
  };

  const mount = async (options: { light?: boolean; locale?: "zh-CN" | "en"; pageOverrides?: Partial<TodoPageProps> } = {}) => {
    if (options.locale) localStorage.setItem(LOCALE_STORAGE_KEY, options.locale);
    else localStorage.removeItem(LOCALE_STORAGE_KEY);
    const ink = options.light ? "24, 24, 30" : "241, 240, 246";
    const fill = options.light ? "#f2f2f5" : "#2f2f37";
    const surfaceStyle = {
      width: "360px",
      height: "360px",
      padding: "14px",
      boxSizing: "border-box",
      "--island-ink-rgb": ink,
      "--island-background-color": fill,
      background: fill,
    } as CSSProperties;
    await act(async () => {
      root.render(
        <StrictMode>
          <div className={options.light ? "stage island-light" : "stage"}>
            <div className="island__surface" style={surfaceStyle}>
              <I18nProvider key={`${options.locale ?? "zh-CN"}-${options.light ? "light" : "dark"}`}>
                <TodoIslandPage {...makeProps(options.pageOverrides)} />
                <div className="timed-stage-probe">
                  <TodoIslandRow
                    todo={task("t-soon", "15:00 评审产品稿")}
                    currentDate="2026-11-09"
                    editable
                    isActive={false}
                    canReorder={false}
                    isDragging={false}
                    isDragOver={false}
                    isEditing={false}
                    titleDraft=""
                    alertState={{ kind: "timed", stage: "approaching", level: "weak", timeKey: "15:00", scheduledMs: 0, minutesDelta: 12 }}
                    onTitleDraftChange={noop}
                    onCommitEdit={noop}
                    onCancelEdit={noop}
                    onStartEdit={noop}
                    onToggle={noop}
                    onStart={noop}
                    onDelete={noop}
                    onTag={noop}
                    onDragStart={noop}
                    onDragMove={noop}
                    onDragEnd={noop}
                    onDragCancel={noop}
                  />
                  <TodoIslandRow
                    todo={task("t-over", "14:00 提交工单")}
                    currentDate="2026-11-09"
                    editable
                    isActive={false}
                    canReorder={false}
                    isDragging={false}
                    isDragOver={false}
                    isEditing={false}
                    titleDraft=""
                    alertState={{ kind: "timed", stage: "overdue", level: "weak", timeKey: "14:00", scheduledMs: 0, minutesDelta: 20 }}
                    onTitleDraftChange={noop}
                    onCommitEdit={noop}
                    onCancelEdit={noop}
                    onStartEdit={noop}
                    onToggle={noop}
                    onStart={noop}
                    onDelete={noop}
                    onTag={noop}
                    onDragStart={noop}
                    onDragMove={noop}
                    onDragEnd={noop}
                    onDragCancel={noop}
                  />
                  <div className="todo-island__list" role="list">
                  <TodoIslandRow
                    todo={task("t-narrow", "14:00 提交季度报销单并抄送部门负责人", {
                      deadline: "2026-11-05",
                      carriedFrom: "2026-11-03",
                    })}
                    currentDate="2026-11-09"
                    editable
                    isActive
                    canReorder={false}
                    isDragging={false}
                    isDragOver={false}
                    isEditing={false}
                    titleDraft=""
                    alertState={{ kind: "timed", stage: "overdue", level: "weak", timeKey: "14:00", scheduledMs: 0, minutesDelta: 125 }}
                    onTitleDraftChange={noop}
                    onCommitEdit={noop}
                    onCancelEdit={noop}
                    onStartEdit={noop}
                    onToggle={noop}
                    onStart={noop}
                    onDelete={noop}
                    onTag={noop}
                    onDragStart={noop}
                    onDragMove={noop}
                    onDragEnd={noop}
                    onDragCancel={noop}
                  />
                  </div>
                  <span className="island__active-task" data-todo-alert="overdue">
                    <span className="island__todo-alert-dot" aria-hidden="true" />
                    14:00 提交工单
                  </span>
                </div>
              </I18nProvider>
            </div>
          </div>
        </StrictMode>,
      );
    });
  };

  try {
    await writePrefs({
      deadlineReminderEnabled: true,
      deadlineApproachingDays: 3,
      deadlineOverdueDays: 2,
      approachingAlertLevel: "weak",
      dueAlertLevel: "strong",
      overdueAlertLevel: "weak",
    });
    await mount();

    const rowAlert = (id: string) =>
      host.querySelector<HTMLElement>(`.todo-island__list [data-todo-id='${id}']`)?.dataset.alert ?? null;
    check(
      rowAlert("s-approaching") === "approaching" &&
        rowAlert("s-due") === "due" &&
        rowAlert("s-overdue-pending") === null &&
        rowAlert("s-overdue-active") === "overdue" &&
        rowAlert("s-done") === null,
      "待办列表按自定义临期天数（3 天）与逾期天数（2 天）在岛上标记临期、到达与逾期加重，未达逾期阈值或已完成项不误标",
    );

    const soonBadge = host.querySelector<HTMLElement>(".timed-stage-probe [data-todo-id='t-soon'] .todo-island-row__timed-alert");
    const overBadge = host.querySelector<HTMLElement>(".timed-stage-probe [data-todo-id='t-over'] .todo-island-row__timed-alert");
    const darkCollapsedColor = getComputedStyle(host.querySelector<HTMLElement>(".timed-stage-probe .island__active-task")!).color;
    check(
      soonBadge?.textContent === "12m 后" && overBadge?.textContent === "超时 20m",
      "带时刻待办处于弱提醒阶段时在行尾展示紧凑的临期与超时徽章",
    );

    const narrow = host.querySelector<HTMLElement>(".timed-stage-probe [data-todo-id='t-narrow']");
    const narrowTitle = narrow?.querySelector<HTMLElement>(".todo-island-row__title");
    const narrowBadges = [...(narrow?.querySelectorAll<HTMLElement>(".todo-island-row__tail-badge") ?? [])];
    const narrowBox = narrow?.getBoundingClientRect();
    check(
      narrow &&
        narrowBox &&
        narrowBox.width <= 340 &&
        narrowBadges.length === 3 &&
        narrow.scrollWidth <= narrow.clientWidth + 1 &&
        (narrowTitle?.getBoundingClientRect().width ?? 0) >= 120 &&
        narrowBadges.every((badge) => badge.getBoundingClientRect().right <= narrowBox.right + 1),
      `窄岛上进行中的待办挂着超时、逾期与顺延三枚徽章时，标题仍留出可读宽度且整行不横向溢出（行宽 ${Math.round(narrowBox?.width ?? 0)}，标题宽 ${Math.round(narrowTitle?.getBoundingClientRect().width ?? 0)}，内容宽 ${narrow?.scrollWidth}）`,
    );

    await writePrefs({
      deadlineReminderEnabled: true,
      deadlineApproachingDays: 3,
      deadlineOverdueDays: 2,
      approachingAlertLevel: "off",
      dueAlertLevel: "off",
      overdueAlertLevel: "off",
    });
    check(
      rowAlert("s-approaching") === null && rowAlert("s-due") === null && rowAlert("s-overdue-active") === null,
      "阶段提醒方式设为不提醒时立即移除岛上弱提醒加重",
    );

    await writePrefs({
      deadlineReminderEnabled: true,
      deadlineApproachingDays: 3,
      deadlineOverdueDays: 2,
      approachingAlertLevel: "weak",
      dueAlertLevel: "weak",
      overdueAlertLevel: "weak",
    });
    await mount({ light: true, locale: "en" });
    const enSoonBadge = host.querySelector<HTMLElement>(".timed-stage-probe [data-todo-id='t-soon'] .todo-island-row__timed-alert");
    const enOverBadge = host.querySelector<HTMLElement>(".timed-stage-probe [data-todo-id='t-over'] .todo-island-row__timed-alert");
    const lightCollapsedColor = getComputedStyle(host.querySelector<HTMLElement>(".timed-stage-probe .island__active-task")!).color;
    check(
      enSoonBadge?.textContent === "in 12m" &&
        enOverBadge?.textContent === "+20m" &&
        lightCollapsedColor !== darkCollapsedColor,
      "浅色岛与英文界面下阶段徽章与收起条加重色正常切换",
    );

    const now = new Date();
    const today = getLocalDateString(now);
    const useSoon = now.getHours() < 23;
    const target = new Date(now.getTime() + (useSoon ? 10 : -20) * 60_000);
    const pad = (n: number) => String(n).padStart(2, "0");
    const liveTitle = `${pad(target.getHours())}:${pad(target.getMinutes())} 临时电话`;
    await writePrefs({
      timedReminderEnabled: true,
      timedApproachingMinutes: 15,
      timedOverdueMinutes: 15,
      approachingAlertLevel: "weak",
      dueAlertLevel: "weak",
      overdueAlertLevel: "weak",
    });
    await mount({ pageOverrides: { currentDate: "2026-11-08", todos: [] } });
    await mount({ pageOverrides: { currentDate: today, todos: [task("t-live", liveTitle)] } });
    check(
      rowAlert("t-live") === (useSoon ? "approaching" : "overdue"),
      "跨天切换到今日并中途新增带时刻待办后立即标记对应弱提醒阶段",
    );
  } finally {
    if (previousPrefs === null) localStorage.removeItem(PREFS_KEY);
    else localStorage.setItem(PREFS_KEY, previousPrefs);
    if (previousLocale === null) localStorage.removeItem(LOCALE_STORAGE_KEY);
    else localStorage.setItem(LOCALE_STORAGE_KEY, previousLocale);
    await act(async () => {
      root.unmount();
    });
    host.remove();
  }
}
