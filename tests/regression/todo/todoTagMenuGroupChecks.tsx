import { act, StrictMode, type CSSProperties } from "react";
import { createRoot } from "react-dom/client";
import { I18nProvider, LOCALE_STORAGE_KEY } from "../../../src/desktop/ui/i18n";
import { TodoIslandPage } from "../../../src/desktop/ui/features/todos/island/TodoIslandPage";
import type { TodoItem, TodoPageMode, TodoPageProps } from "../../../src/desktop/ui/features/todos/types";

type CheckFn = (condition: unknown, label: string) => void;

type Rgba = { r: number; g: number; b: number; a: number };

function parseColor(raw: string): Rgba | null {
  const match = raw.match(/^rgba?\(([^)]+)\)/);
  if (!match) return null;
  const parts = match[1].split(/[ ,/]+/).filter(Boolean).map(Number);
  return { r: parts[0], g: parts[1], b: parts[2], a: parts.length > 3 ? parts[3] : 1 };
}

function blend(top: Rgba, bottom: Rgba): Rgba {
  return {
    r: top.r * top.a + bottom.r * (1 - top.a),
    g: top.g * top.a + bottom.g * (1 - top.a),
    b: top.b * top.a + bottom.b * (1 - top.a),
    a: 1,
  };
}

function luminance({ r, g, b }: Rgba): number {
  const channel = (value: number) => {
    const unit = value / 255;
    return unit <= 0.03928 ? unit / 12.92 : ((unit + 0.055) / 1.055) ** 2.4;
  };
  return 0.2126 * channel(r) + 0.7152 * channel(g) + 0.0722 * channel(b);
}

function contrastRatio(fgRaw: string, bgRaw: string): number {
  const fg = parseColor(fgRaw);
  const bg = parseColor(bgRaw);
  if (!fg || !bg) return 0;
  const solidBg = bg.a >= 0.99 ? bg : blend(bg, { r: 242, g: 242, b: 245, a: 1 });
  const solidFg = blend(fg, solidBg);
  const [hi, lo] = [luminance(solidFg), luminance(solidBg)].sort((a, b) => b - a);
  return (hi + 0.05) / (lo + 0.05);
}

export async function runTodoTagMenuGroupChecks({ check }: { check: CheckFn }) {
  const calls: string[] = [];
  const noop = () => undefined;
  const plain: TodoItem = { id: "g-plain", title: "整理会议纪要", completed: false, createdAt: 0 };
  const full: TodoItem = {
    id: "g-full",
    title: "09:30 季度复盘",
    completed: false,
    createdAt: 1,
    deadline: "2026-11-20",
    priority: "medium",
    color: "blue",
    recurrence: { kind: "weekly" },
  };

  const makeProps = (pageMode: TodoPageMode): TodoPageProps => ({
    todos: [plain, full],
    dailyNote: "",
    draft: "",
    activeTodoId: null,
    currentDate: "2026-11-09",
    pageMode,
    archives: [],
    selectedArchive: null,
    saveState: "idle",
    enableTodoReorder: false,
    scrollStartRows: 5,
    draftDate: null,
    scheduledTodos: [{ id: "g-sched", title: "续费域名", date: "2026-11-15", createdAt: 0 }],
    onDraftChange: noop,
    onDraftDateChange: noop,
    onAddTodo: () => true,
    projects: ["工作"],
    canCreateProject: false,
    onCreateProject: () => undefined,
    onShowUpcoming: noop,
    onDeleteScheduledTodo: noop,
    onTagScheduledTodo: (id, tags) => {
      calls.push(`sched:${id}:${JSON.stringify(tags, (_, v) => (v === undefined ? null : v))}`);
    },
    onToggleTodo: noop,
    onUpdateTodo: noop,
    onTagTodo: (id, tags) => {
      calls.push(`todo:${id}:${JSON.stringify(tags, (_, v) => (v === undefined ? null : v))}`);
    },
    onStartTodo: noop,
    onDeleteTodo: noop,
    onReorderTodo: noop,
    onSaveToday: noop,
    onShowArchive: noop,
    onShowDaily: noop,
    onShowToday: noop,
    onDailyNoteChange: noop,
    onSelectArchive: noop,
  });

  const host = document.createElement("div");
  host.style.cssText = "position: fixed; top: 16px; left: 16px; z-index: 900;";
  document.body.append(host);
  const root = createRoot(host);
  const previousLocale = localStorage.getItem(LOCALE_STORAGE_KEY);
  const previousLang = document.documentElement.lang;

  const wait = (ms: number) => act(async () => { await new Promise((resolve) => setTimeout(resolve, ms)); });
  const settle = async (done: () => boolean, ms = 1500) => {
    for (let spent = 0; !done() && spent < ms; spent += 30) await wait(30);
  };
  const click = (el: HTMLElement | null) => act(async () => { el!.click(); });
  const press = (target: Element, key: string) => act(async () => {
    target.dispatchEvent(new KeyboardEvent("keydown", { key, bubbles: true, cancelable: true }));
  });
  const menu = () => document.querySelector<HTMLElement>(".row-menu");
  const closeAny = async () => {
    if (!menu() && !document.querySelector(".todo-date-calendar")) return;
    await act(async () => { document.body.dispatchEvent(new PointerEvent("pointerdown", { bubbles: true })); });
    await settle(() => !menu() && !document.querySelector(".todo-date-calendar"));
  };

  const mountStage = async (options: { light?: boolean; pageMode?: TodoPageMode; locale?: "zh-CN" | "en" }) => {
    await closeAny();
    if (options.locale) localStorage.setItem(LOCALE_STORAGE_KEY, options.locale);
    else localStorage.removeItem(LOCALE_STORAGE_KEY);
    const ink = options.light ? "24, 24, 30" : "241, 240, 246";
    const fill = options.light ? "#f2f2f5" : "#000000";
    const surfaceStyle = {
      width: "340px",
      height: "240px",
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
            <div className="island">
              <div className="island__surface" style={surfaceStyle}>
                <I18nProvider key={`${options.locale ?? "zh-CN"}-${options.light ? "light" : "dark"}-${options.pageMode ?? "today"}`}>
                  <TodoIslandPage {...makeProps(options.pageMode ?? "today")} />
                </I18nProvider>
              </div>
            </div>
          </div>
        </StrictMode>,
      );
    });
  };

  const groupSummary = () => {
    const groups = [...document.querySelectorAll<HTMLElement>(".row-menu [role='group']")];
    return groups.map((group) => {
      const labelId = group.getAttribute("aria-labelledby");
      const heading = labelId ? document.getElementById(labelId)?.textContent : null;
      const items = [...group.querySelectorAll<HTMLButtonElement>("[role='menuitem'], [role='menuitemradio'], [role='menuitemcheckbox']")].map((item) => item.textContent);
      return { heading, items, group };
    });
  };

  try {
    await mountStage({ light: false, pageMode: "today" });
    const rows = () => [...host.querySelectorAll<HTMLElement>(".todo-list [data-todo-id]")];

    await click(host.querySelector<HTMLElement>(".todo-island__header .island-list-icon-button[aria-haspopup='menu']"));
    await settle(() => Boolean(menu()));
    const flatMenuStyle = getComputedStyle(menu()!);
    const flatItemStyle = getComputedStyle(menu()!.querySelector<HTMLElement>(".row-menu__item")!);
    check(
      menu()!.querySelectorAll("[role='group']").length === 0
        && menu()!.querySelectorAll("[role='separator']").length === 0
        && flatMenuStyle.scrollbarWidth === "none"
        && flatItemStyle.minWidth === "auto",
      "未传分组的通用 RowMenu 保持扁平结构、隐藏原生滚动条及原有菜单项尺寸样式",
    );
    await closeAny();

    await click(host.querySelector<HTMLElement>(".todo-island__project-pick"));
    await settle(() => Boolean(menu()));
    check(
      menu()!.querySelectorAll("[role='group']").length === 0
        && menu()!.querySelectorAll("[role='separator']").length === 0
        && getComputedStyle(menu()!).scrollbarWidth === "none"
        && getComputedStyle(menu()!.querySelector<HTMLElement>(".row-menu__item")!).minWidth === "auto",
      "待办添加框的项目菜单保持无分组原貌、隐藏原生滚动条与尺寸样式",
    );
    await closeAny();

    const plainTrigger = rows()[0].querySelector<HTMLButtonElement>(".todo-tag-button")!;
    await click(plainTrigger);
    await settle(() => Boolean(menu()));
    const plainGroups = groupSummary();
    check(
      plainGroups.map((entry) => entry.heading).join("|") === "截止日|时间|优先级|颜色|重复"
        && menu()!.querySelectorAll("[role='separator']").length === 4
        && getComputedStyle(menu()!).scrollbarWidth === "none"
        && getComputedStyle(menu()!.querySelector<HTMLElement>(".row-menu__item")!).minWidth === "0px",
      "今日待办旗帜菜单按截止日、时间、优先级、颜色、重复分为五组并带四条分隔线、隐藏原生滚动条与分组专属样式",
    );
    check(
      plainGroups.map((entry) => entry.items.join(",")).join("|")
        === "截止日…|定在几点…|高优先级,中优先级,低优先级|红色,橙色,黄色,绿色,蓝色,紫色|每天重复,法定工作日重复,每周重复,每月重复,每年重复,每年重复（农历）",
      "五组内各选项顺序保持不变，定在几点排在第二组无需滚到底部",
    );

    const darkMenuBg = getComputedStyle(menu()!).backgroundColor;
    const darkRatios = [...menu()!.querySelectorAll<HTMLElement>(".row-menu__group-label")].map((el) =>
      contrastRatio(getComputedStyle(el).color, darkMenuBg),
    );
    const separator = menu()!.querySelector<HTMLElement>("[role='separator']")!;
    const sepColor = parseColor(getComputedStyle(separator).backgroundColor);
    check(
      darkRatios.length === 5 && darkRatios.every((ratio) => ratio >= 3) && separator.offsetHeight >= 1 && Boolean(sepColor && sepColor.a > 0),
      `深色岛分组标题对比度达标（最低 ${Math.min(...darkRatios).toFixed(2)}:1）且分隔线清晰可见`,
    );

    const surfaceRect = host.querySelector<HTMLElement>(".island__surface")!.getBoundingClientRect();
    const menuRect = menu()!.getBoundingClientRect();
    check(
      menuRect.left >= surfaceRect.left && menuRect.right <= surfaceRect.right && menuRect.top >= surfaceRect.top && menuRect.bottom <= surfaceRect.bottom,
      "紧凑岛宽高下分组菜单限制在 .island__surface 内部，不溢出到穿透区",
    );

    plainTrigger.focus();
    await press(plainTrigger, "ArrowDown");
    const enabledItems = () => [...menu()!.querySelectorAll<HTMLButtonElement>("[role='menuitem']:not(:disabled), [role='menuitemradio']:not(:disabled), [role='menuitemcheckbox']:not(:disabled)")];
    check(document.activeElement === enabledItems()[0], "按 ↓ 进入第一组第一项");
    await press(document.activeElement!, "ArrowDown");
    check(document.activeElement === enabledItems()[1] && document.activeElement?.textContent === "定在几点…", "继续按 ↓ 跨过分组分隔线进入第二组");
    await press(document.activeElement!, "ArrowUp");
    await press(document.activeElement!, "ArrowUp");
    check(document.activeElement === enabledItems()[enabledItems().length - 1], "第一项再按 ↑ 绕回最后一组末尾");
    await press(document.activeElement!, "Escape");
    check(!menu() && document.activeElement === plainTrigger, "按 Esc 关闭分组菜单并将焦点归还旗帜按钮");

    await click(rows()[1].querySelector<HTMLButtonElement>(".todo-tag-button"));
    await settle(() => Boolean(menu()));
    const fullGroups = groupSummary();
    check(
      fullGroups[0].items.join("|") === "更改截止日（11-20）|清除截止日"
        && fullGroups[1].items.join("|") === "改时间（09:30）|清除时间"
        && fullGroups[2].items.slice(-1)[0] === "不设优先级"
        && fullGroups[3].items.slice(-1)[0] === "不设颜色"
        && fullGroups[4].items.slice(-1)[0] === "取消重复",
      "已设属性时清除与更改项准确归入各自所属分组末尾",
    );
    const checkedLabels = [...menu()!.querySelectorAll<HTMLButtonElement>("[role='menuitemradio'][aria-checked='true']")].map((el) => el.textContent);
    const anyDisabledRadio = [...menu()!.querySelectorAll<HTMLButtonElement>("[role='menuitemradio']:disabled")];
    check(checkedLabels.join("|") === "中优先级|蓝色|每周重复" && anyDisabledRadio.length === 0, "已选的优先级、颜色和重复规则标为 menuitemradio 且未禁用");
    const firstEnabled = enabledItems();
    const highItem = firstEnabled.find((item) => item.textContent === "高优先级")!;
    highItem.focus();
    await press(highItem, "ArrowDown");
    check(document.activeElement?.textContent === "中优先级", "键盘 ↓ 正常经过当前选中的单选项而不跳过");

    const clearDeadlineBtn = [...menu()!.querySelectorAll<HTMLButtonElement>("[role='menuitem']")].find((item) => item.textContent === "清除截止日")!;
    await click(clearDeadlineBtn);
    check(calls.includes("todo:g-full:{\"deadline\":null}") && !menu(), "点击分组内清除截止日触发相同回调载荷并关闭菜单");

    await click(rows()[0].querySelector<HTMLButtonElement>(".todo-tag-button"));
    await settle(() => Boolean(menu()));
    await click([...menu()!.querySelectorAll<HTMLButtonElement>("[role='menuitem']")].find((item) => item.textContent === "截止日…")!);
    await settle(() => Boolean(document.querySelector(".todo-date-calendar")));
    check(Boolean(document.querySelector(".todo-date-calendar")) && !menu(), "点击第一组截止日仍正常打开月历浮层");
    await closeAny();

    await mountStage({ light: true, pageMode: "upcoming" });
    await click(host.querySelector<HTMLButtonElement>(".scheduled-list__item .todo-tag-button"));
    await settle(() => Boolean(menu()));
    const upcomingGroups = groupSummary();
    const lightMenuBg = getComputedStyle(menu()!).backgroundColor;
    const lightRatios = [...menu()!.querySelectorAll<HTMLElement>(".row-menu__group-label")].map((el) =>
      contrastRatio(getComputedStyle(el).color, lightMenuBg),
    );
    check(
      upcomingGroups.map((entry) => entry.heading).join("|") === "截止日|时间|优先级|颜色|重复"
        && lightRatios.length === 5
        && lightRatios.every((ratio) => ratio >= 3),
      `已安排列表浅色岛旗帜菜单同样分五组且标题对比度达标（最低 ${Math.min(...lightRatios).toFixed(2)}:1）`,
    );
    await click([...menu()!.querySelectorAll<HTMLButtonElement>("[role='menuitem'], [role='menuitemradio']")].find((item) => item.textContent === "高优先级")!);
    check(calls.includes("sched:g-sched:{\"priority\":\"high\"}"), "已安排列表分组菜单点击选项回调载荷不变");

    await mountStage({ light: false, pageMode: "today", locale: "en" });
    await click(rows()[0].querySelector<HTMLButtonElement>(".todo-tag-button"));
    await settle(() => Boolean(menu()));
    const enGroups = groupSummary();
    const textFits = [...menu()!.querySelectorAll<HTMLElement>(".row-menu__group-label, .row-menu__item span")].every(
      (el) => el.scrollWidth <= el.clientWidth + 1,
    );
    check(
      enGroups.map((entry) => entry.heading).join("|") === "Deadline|Time|Priority|Color|Repeat" && textFits,
      "英文界面五组标题完整显示且窄菜单内文字不溢出",
    );
    await closeAny();
  } finally {
    await closeAny();
    if (previousLocale === null) localStorage.removeItem(LOCALE_STORAGE_KEY);
    else localStorage.setItem(LOCALE_STORAGE_KEY, previousLocale);
    document.documentElement.lang = previousLang || "zh-CN";
    try {
      await act(async () => { root.unmount(); });
    } catch {
      void 0;
    }
    host.remove();
  }
}
