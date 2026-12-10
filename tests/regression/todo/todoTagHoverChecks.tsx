import { act, StrictMode, type CSSProperties } from "react";
import { createRoot } from "react-dom/client";
import { IconButtonTooltip } from "../../../src/desktop/ui/components/IconButtonTooltip";
import { TodoIslandPage } from "../../../src/desktop/ui/features/todos/island/TodoIslandPage";
import type { TodoArchive, TodoItem, TodoPageMode, TodoPageProps } from "../../../src/desktop/ui/features/todos/types";
import { I18nProvider, LOCALE_STORAGE_KEY } from "../../../src/desktop/ui/i18n";

type CheckFn = (condition: unknown, label: string) => void;

export async function runTodoTagHoverChecks({ check }: { check: CheckFn }) {
  const noop = () => undefined;
  const task = (id: string, title: string, extra: Partial<TodoItem> = {}): TodoItem => ({ id, title, completed: false, createdAt: 0, ...extra });
  const todos: TodoItem[] = [
    task("h-full", "09:30 季度复盘", { priority: "high", color: "red", recurrence: { kind: "weekly" }, deadline: "2026-11-20" }),
    task("h-partial", "交周报", { color: "blue", recurrence: { kind: "daily", interval: 3 } }),
    task("h-plain", "整理会议纪要"),
    task("h-time-only", "09:00 站会同步"),
    task("h-bottom", "18:00 备份数据", { priority: "low", color: "purple", recurrence: { kind: "monthly" }, deadline: "2026-11-30" }),
  ];
  const archiveReview: TodoArchive = {
    date: "2026-11-05",
    todos: [
      task("h-arch", "08:30 晨读", { completed: true, priority: "high", color: "purple", recurrence: { kind: "workdays" } }),
      task("h-arch-untouched", "10:00 归档纪要", { completed: true, deadline: "2026-11-06" }),
    ],
    dailyNote: "",
    savedAt: 0,
    savedToDisk: true,
  };
  const makeProps = (pageMode: TodoPageMode): TodoPageProps => ({
    todos, dailyNote: "", draft: "", activeTodoId: null, currentDate: "2026-11-09", pageMode,
    archives: [archiveReview], selectedArchive: pageMode === "review" ? archiveReview : null, saveState: "idle",
    enableTodoReorder: false, scrollStartRows: 6, draftDate: null,
    scheduledTodos: [
      { id: "h-sched", title: "14:00 续费域名", date: "2026-11-15", createdAt: 0, priority: "medium", color: "red", deadline: "2026-11-25" },
      { id: "h-sched-deadline", title: "提交年度预算", date: "2026-11-15", createdAt: 1, deadline: "2026-11-28" },
    ],
    onDraftChange: noop, onDraftDateChange: noop, onAddTodo: () => true, projects: [], canCreateProject: false, onCreateProject: () => undefined,
    onShowUpcoming: noop, onDeleteScheduledTodo: noop, onTagScheduledTodo: noop, onToggleTodo: noop, onUpdateTodo: noop,
    onTagTodo: noop, onStartTodo: noop, onDeleteTodo: noop, onReorderTodo: noop, onSaveToday: noop,
    onShowArchive: noop, onShowDaily: noop, onShowToday: noop, onDailyNoteChange: noop, onSelectArchive: noop,
  });

  const host = document.createElement("div");
  host.style.cssText = "position: fixed; top: 16px; left: 16px; z-index: 920;";
  document.body.append(host);
  const root = createRoot(host);
  const previousLocale = localStorage.getItem(LOCALE_STORAGE_KEY);
  const previousLang = document.documentElement.lang;

  const wait = (ms: number) => act(async () => { await new Promise((resolve) => setTimeout(resolve, ms)); });
  const settle = async (done: () => boolean, ms = 1500) => { for (let spent = 0; !done() && spent < ms; spent += 30) await wait(30); };
  const click = (el: HTMLElement | null) => act(async () => { el!.click(); });
  const hover = async (target: HTMLElement) => {
    const box = target.getBoundingClientRect();
    await act(async () => { target.dispatchEvent(new PointerEvent("pointerover", { bubbles: true, clientX: box.left + box.width / 2, clientY: box.top + box.height / 2 })); });
  };
  const leave = async (target: HTMLElement) => {
    await act(async () => { target.dispatchEvent(new PointerEvent("pointerout", { bubbles: true, relatedTarget: document.body })); });
  };
  const card = () => document.querySelector<HTMLElement>(".island-hover-card");
  const cardLines = () => [...document.querySelectorAll<HTMLElement>(".island-hover-card .island-hover-card__line")].map((el) => el.textContent);
  const menu = () => document.querySelector<HTMLElement>(".row-menu");
  const dialog = () => document.querySelector<HTMLElement>(".todo-date-calendar");
  const closeOverlays = async () => {
    if (!menu() && !dialog()) return;
    await act(async () => { document.body.dispatchEvent(new PointerEvent("pointerdown", { bubbles: true })); });
    await settle(() => !menu() && !dialog());
  };

  const mountStage = async (options: { light?: boolean; pageMode?: TodoPageMode; locale?: "zh-CN" | "en" }) => {
    await closeOverlays();
    if (options.locale) localStorage.setItem(LOCALE_STORAGE_KEY, options.locale);
    else localStorage.removeItem(LOCALE_STORAGE_KEY);
    const ink = options.light ? "24, 24, 30" : "241, 240, 246";
    const fill = options.light ? "#f2f2f5" : "#2f2f37";
    const surfaceStyle = { width: "360px", height: "306px", padding: "14px", boxSizing: "border-box", "--island-ink-rgb": ink, "--island-background-color": fill, background: fill } as CSSProperties;
    await act(async () => {
      root.render(
        <StrictMode>
          <div className={options.light ? "stage island-light" : "stage"} style={{ "--island-background-color": fill } as CSSProperties}>
            <div className="island">
              <div className="island__surface" style={surfaceStyle}>
                <I18nProvider key={`${options.locale ?? "zh-CN"}-${options.light ? "light" : "dark"}-${options.pageMode ?? "today"}`}>
                  <TodoIslandPage {...makeProps(options.pageMode ?? "today")} />
                </I18nProvider>
              </div>
              <IconButtonTooltip delay={60} />
            </div>
          </div>
        </StrictMode>,
      );
    });
  };

  try {
    await mountStage({ pageMode: "today" });
    const rows = () => [...host.querySelectorAll<HTMLElement>(".todo-list [data-todo-id]")];
    const [fullBtn, partialBtn, plainBtn, timeOnlyBtn, bottomBtn] = rows().map((row) => row.querySelector<HTMLButtonElement>(".todo-tag-button")!);

    check(!fullBtn.hasAttribute("title") && Boolean(fullBtn.closest(".island-hover-card__anchor")), "已设标签的按钮由 IslandHoverCard 承载且不挂原生 title");
    await hover(fullBtn);
    await settle(() => Boolean(card()));
    check(
      cardLines().join("|") === "高优先级|颜色：红色|每周重复|时间：09:30|截止日：2026-11-20" && document.querySelectorAll(".island-hover-card").length === 1,
      "悬停已设全部属性的待办图标按顺序列出优先级、颜色、重复、时间和截止日，且不双重弹出提示",
    );
    const darkBg = getComputedStyle(card()!).backgroundColor;
    const darkFg = getComputedStyle(card()!.querySelector<HTMLElement>(".island-hover-card__line")!).color;
    const dotBg = getComputedStyle(card()!.querySelector<HTMLElement>(".island-hover-card__dot")!).backgroundColor;
    const inlineDotBg = getComputedStyle(rows()[0].querySelector<HTMLElement>(".todo-tag-dot")!).backgroundColor;
    check(card()!.querySelectorAll(".island-hover-card__dot").length === 1 && dotBg !== "rgba(0, 0, 0, 0)" && dotBg === inlineDotBg, "仅颜色行渲染非透明主题色点且与行内色点颜色一致");
    check(card()!.getBoundingClientRect().top >= fullBtn.getBoundingClientRect().bottom, "顶部待办行的悬浮卡默认向下弹出");

    await click(fullBtn);
    await settle(() => Boolean(menu()));
    check(!card(), "打开标签下拉菜单时立即隐藏悬浮卡");
    await hover(fullBtn);
    await wait(260);
    check(!card(), "下拉菜单打开期间再次悬停触发器也不弹出悬浮卡");

    await click([...menu()!.querySelectorAll<HTMLButtonElement>("[role='menuitem']")].find((el) => el.textContent?.includes("更改截止日"))!);
    await settle(() => Boolean(dialog()) && !menu());
    await hover(fullBtn);
    await wait(260);
    check(!card(), "截止日弹窗打开期间隐藏并抑制悬浮卡");
    await closeOverlays();

    await click(fullBtn);
    await settle(() => Boolean(menu()));
    await click([...menu()!.querySelectorAll<HTMLButtonElement>("[role='menuitem']")].find((el) => el.textContent?.includes("改时间"))!);
    await settle(() => Boolean(dialog()) && !menu());
    await hover(fullBtn);
    await wait(260);
    check(!card(), "时间选择弹窗打开期间隐藏并抑制悬浮卡");
    await closeOverlays();
    await leave(fullBtn);

    await hover(partialBtn);
    await settle(() => Boolean(card()));
    check(cardLines().join("|") === "颜色：蓝色|每 3 天重复", "未设置的项不显示，自定义重复间隔正确格式化");
    await leave(partialBtn);
    await settle(() => !card());

    check(!plainBtn.closest(".island-hover-card__anchor"), "未设置任何标签的按钮不包裹 IslandHoverCard");
    plainBtn.style.opacity = "1";
    await hover(plainBtn);
    await settle(() => Boolean(card()));
    check(cardLines().join("|") === "「整理会议纪要」的优先级、颜色和重复", "未设置任何标签时沿用 IconButtonTooltip 操作提示");
    await leave(plainBtn);
    plainBtn.style.opacity = "";
    await settle(() => !card());

    check(!timeOnlyBtn.classList.contains("todo-tag-button--set") && timeOnlyBtn.hasAttribute("title") && !timeOnlyBtn.closest(".island-hover-card__anchor"), "只有开头时间但未设标签的按钮不包裹 IslandHoverCard");
    timeOnlyBtn.style.opacity = "1";
    await hover(timeOnlyBtn);
    await settle(() => Boolean(card()));
    check(cardLines().join("|") === "「09:00 站会同步」的优先级、颜色和重复", "只有开头时间但未设标签时仍显示原 IconButtonTooltip 操作提示");
    await leave(timeOnlyBtn);
    timeOnlyBtn.style.opacity = "";
    await settle(() => !card());

    const islandRect = host.querySelector<HTMLElement>(".island")!.getBoundingClientRect();
    const bottomBtnRect = bottomBtn.getBoundingClientRect();
    await hover(bottomBtn);
    await settle(() => Boolean(card()));
    const flippedRect = card()!.getBoundingClientRect();
    check(flippedRect.bottom <= bottomBtnRect.top && flippedRect.top >= 0 && flippedRect.bottom <= islandRect.bottom, "靠近面板底边的待办行悬浮卡自动向上翻转");
    await leave(bottomBtn);
    await settle(() => !card());

    await mountStage({ light: true, pageMode: "upcoming" });
    const [schedBtn, schedDeadlineBtn] = [...host.querySelectorAll<HTMLButtonElement>(".scheduled-list__item .todo-tag-button")];
    await hover(schedBtn);
    await settle(() => Boolean(card()));
    const lightBg = getComputedStyle(card()!).backgroundColor;
    const lightFg = getComputedStyle(card()!.querySelector<HTMLElement>(".island-hover-card__line")!).color;
    const lightDotBg = getComputedStyle(card()!.querySelector<HTMLElement>(".island-hover-card__dot")!).backgroundColor;
    const lightInlineDotBg = getComputedStyle(host.querySelector<HTMLElement>(".scheduled-list__item .todo-tag-dot")!).backgroundColor;
    check(
      cardLines().join("|") === "中优先级|颜色：红色|时间：14:00|截止日：2026-11-25" && lightBg !== darkBg && lightFg !== darkFg && lightDotBg === lightInlineDotBg && lightDotBg !== dotBg,
      "已安排列表与浅色岛下悬浮卡显示配置信息且色点与行内浅色 token 一致",
    );
    await leave(schedBtn);
    await settle(() => !card());

    check(!schedDeadlineBtn.classList.contains("todo-tag-button--set") && schedDeadlineBtn.hasAttribute("title") && !schedDeadlineBtn.closest(".island-hover-card__anchor"), "只有截止日但未设标签的按钮不包裹 IslandHoverCard");
    schedDeadlineBtn.style.opacity = "1";
    await hover(schedDeadlineBtn);
    await settle(() => Boolean(card()));
    check(cardLines().join("|") === "「提交年度预算」的优先级、颜色和重复", "只有截止日但未设标签时仍显示原 IconButtonTooltip 操作提示");
    await leave(schedDeadlineBtn);
    schedDeadlineBtn.style.opacity = "";
    await settle(() => !card());

    await mountStage({ pageMode: "review" });
    const archRows = [...host.querySelectorAll<HTMLElement>(".todo-list [data-todo-id]")];
    check(!archRows[1].querySelector(".todo-tag-marks") && !archRows[1].querySelector(".island-hover-card__anchor"), "归档只读态下只有时间和截止日但无标签的待办不渲染悬浮卡");
    const archMarks = archRows[0].querySelector<HTMLElement>(".todo-tag-marks")!;
    await hover(archMarks);
    await settle(() => Boolean(card()));
    check(cardLines().join("|") === "高优先级|颜色：紫色|法定工作日重复|时间：08:30", "归档回看只读态悬停标签图标也显示配置信息");
    await leave(archMarks);
    await settle(() => !card());

    await mountStage({ locale: "en", pageMode: "today" });
    const enBtn = host.querySelectorAll<HTMLElement>(".todo-list [data-todo-id]")[0].querySelector<HTMLButtonElement>(".todo-tag-button")!;
    await hover(enBtn);
    await settle(() => Boolean(card()));
    const enCard = card()!;
    check(cardLines().join("|") === "High priority|Color: Red|Repeat weekly|Time: 09:30|Deadline: 2026-11-20" && enCard.scrollWidth <= enCard.clientWidth, "英文界面下悬浮卡文案完整且不水平溢出");
    await leave(enBtn);
    await settle(() => !card());
  } finally {
    await closeOverlays();
    if (previousLocale === null) localStorage.removeItem(LOCALE_STORAGE_KEY);
    else localStorage.setItem(LOCALE_STORAGE_KEY, previousLocale);
    document.documentElement.lang = previousLang;
    await act(async () => { root.unmount(); });
    host.remove();
  }
}
