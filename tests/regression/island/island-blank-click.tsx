import { act, StrictMode } from "react";
import { createRoot } from "react-dom/client";
import { mockIPC } from "@tauri-apps/api/mocks";
import "../../../src/desktop/ui/styles/tokens.css";
import "../../../src/desktop/ui/features/ai-services/plugin/services";
import "../../../src/desktop/ui/windows/island/IslandApp";
import { TodoIslandPage } from "../../../src/desktop/ui/features/todos/island/TodoIslandPage";
import type { TodoPageProps } from "../../../src/desktop/ui/features/todos/types";
import { IslandShell } from "../../../src/desktop/ui/windows/island/IslandShell";
import { IslandPages } from "../../../src/desktop/ui/windows/island/IslandPages";
import { useIslandKeyboard } from "../../../src/desktop/ui/windows/island/useIslandKeyboard";
import type { IslandFeatures } from "../../../src/desktop/ui/windows/island/features";
import { normalizeSettings } from "../../../src/desktop/ui/lib/settings/settings";
import { requestTranslationHandoffOpen, saveTranslationHandoff } from "../../../src/desktop/ui/lib/translation-handoff/storage";
import { animationsDone, until } from "../shared/pollUntil";
import { runBlankSubviewChecks, subviewIpcMock } from "./islandBlankSubviewChecks";
import { runCollapseOverlayChecks } from "./islandCollapseOverlayChecks";
import { runTranslationMenuChecks } from "./islandTranslationMenuChecks";

Object.assign(globalThis, { isTauri: true, IS_REACT_ACT_ENVIRONMENT: true });
let islandMenuCloseCalls = 0;
mockIPC((command, payload) => {
  if (command === "island_menu_close") {
    islandMenuCloseCalls += 1;
    return undefined;
  }
  const mocked = subviewIpcMock(command, payload);
  if (mocked !== undefined) return mocked;
  if (command === "has_translation_secret") return true;
  if (command === "read_translation_clipboard") return "";
  if (command === "list_plugin_views") return { views: [], status: [] };
  if (command === "get_qq_mail_state") return [];
  if (command === "get_default_todo_save_directory" || command === "get_legacy_todo_save_directory") return "";
  return undefined;
}, { shouldMockEvents: true });

const OUTPUT = "Click blank space to close the island.";
saveTranslationHandoff("", OUTPUT);
requestTranslationHandoffOpen();

const FEATURES: IslandFeatures = { todo: true, music: false, clipboard: false, shelf: false, qq: false, wechat: false, qqMail: false, agents: false, translation: true, calendar: false, screenshots: false, timer: false };
const SETTINGS = normalizeSettings({});
const noop = () => {};
let collapses = 0;
const deletedTodoIds: string[] = [];

const TODO_PROPS: TodoPageProps = {
  todos: [
    { id: "t1", title: "整理待办旗帜菜单", completed: false, createdAt: 0 },
    { id: "t2", title: "买咖啡豆", completed: true, createdAt: 1 },
  ],
  dailyNote: "",
  draft: "",
  activeTodoId: null,
  currentDate: "2026-11-09",
  pageMode: "today",
  archives: [],
  selectedArchive: null,
  saveState: "idle",
  enableTodoReorder: false,
  scrollStartRows: 5,
  draftDate: null,
  scheduledTodos: [],
  onDraftChange: noop,
  onDraftDateChange: noop,
  onAddTodo: () => false,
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
  onDeleteTodo: (id) => { deletedTodoIds.push(id); },
  onReorderTodo: noop,
  onSaveToday: noop,
  onShowArchive: noop,
  onShowDaily: noop,
  onShowToday: noop,
  onDailyNoteChange: noop,
  onSelectArchive: noop,
};

function TodoIsland() {
  useIslandKeyboard(() => { collapses += 1; }, noop, "expanded", FEATURES, "todo", noop, "Alt", "Ctrl+Tab", "Ctrl+Shift+Tab");
  return <div className="stage stage--expanded">
    <IslandShell
      mode="expanded" page="todo" isTucked={false} isDetached={true} showTitle={false}
      showCollapsedText={true} appearanceMode="classic" nativeGlassState="disabled" features={FEATURES}
      onOpenPage={noop} onPageChange={noop} onWindowDragStart={noop} onCollapse={() => { collapses += 1; }}
      onResetPosition={noop} minimizesToTray onMinimize={noop} onOpenSettings={noop} onOpenTranslator={noop} onTuck={noop} onReveal={noop}
      pageDigitModifiers="Alt" hoverSwitchPage={false} hoverSwitchDelayMs={0}>
      <TodoIslandPage {...TODO_PROPS} />
    </IslandShell>
  </div>;
}

function Island() {
  return <div className="stage stage--expanded">
    <IslandShell
      mode="expanded" page="translation" isTucked={false} isDetached={true} showTitle={false}
      showCollapsedText={true} appearanceMode="classic" nativeGlassState="disabled" features={FEATURES}
      onOpenPage={noop} onPageChange={noop} onWindowDragStart={noop} onCollapse={() => { collapses += 1; }}
      onResetPosition={noop} minimizesToTray onMinimize={noop} onOpenSettings={noop} onOpenTranslator={noop} onTuck={noop} onReveal={noop}
      pageDigitModifiers="Alt" hoverSwitchPage={false} hoverSwitchDelayMs={0}>
      <IslandPages page="translation" mode="expanded" settings={SETTINGS} features={FEATURES} />
    </IslandShell>
  </div>;
}

const messages: string[] = [];
function check(condition: unknown, label: string) {
  if (!condition) throw new Error(label);
  messages.push(`PASS ${label}`);
}
const results = document.getElementById("results")!;
const root = document.getElementById("island")!;
const find = <T extends Element = HTMLElement>(selector: string) => root.querySelector<T>(selector);
const describe = (element: Element | null) => element ? `${element.localName}.${[...element.classList].join(".")}` : "nothing";

async function pressAt(x: number, y: number) {
  const target = document.elementFromPoint(x, y);
  if (!target) throw new Error(`nothing at ${x},${y}`);
  const down = { bubbles: true, cancelable: true, composed: true, view: window, clientX: x, clientY: y, button: 0, buttons: 1 };
  const up = { ...down, buttons: 0 };
  const pointer = { pointerId: 1, pointerType: "mouse", isPrimary: true };
  await act(async () => {
    target.dispatchEvent(new PointerEvent("pointerdown", { ...down, ...pointer }));
    target.dispatchEvent(new MouseEvent("mousedown", down));
    target.dispatchEvent(new PointerEvent("pointerup", { ...up, ...pointer }));
    target.dispatchEvent(new MouseEvent("mouseup", up));
    target.dispatchEvent(new MouseEvent("click", { ...up, detail: 1 }));
  });
  return target;
}

function centerSpot(element: Element) {
  const box = element.getBoundingClientRect();
  return { x: Math.round(box.left + box.width / 2), y: Math.round(box.top + box.height / 2) };
}

function footSpot(foot: Element) {
  const button = foot.querySelector("button")!.getBoundingClientRect();
  const box = foot.getBoundingClientRect();
  return { x: Math.round(box.left + Math.min(12, (button.left - box.left) / 2)), y: Math.round(box.top + box.height / 2) };
}

async function runTodoOverlayChecks() {
  check(await until(() => find(".todo-tag-button") && find("#island-panel[aria-hidden='false']") && animationsDone(root), 4000), "展开的岛上是待办页");
  const openTagMenu = async () => {
    const flagSpot = centerSpot(find(".todo-tag-button")!);
    await pressAt(flagSpot.x, flagSpot.y);
    check(await until(() => document.querySelector(".row-menu[role='menu']")), "点待办旗帜打开下拉菜单");
  };
  const panelBox = find("#island-panel")!.getBoundingClientRect();
  const panelBlank = { x: Math.round(panelBox.left + 28), y: Math.round(panelBox.bottom - 24) };
  const headerBox = find(".island__header")!.getBoundingClientRect();
  const collapseBox = find(".island__collapse-target")!.getBoundingClientRect();
  const collapseSpot = { x: Math.round(collapseBox.left + 16), y: Math.round(headerBox.top + headerBox.height / 2) };
  const dotsBox = find(".editor-dots")!.getBoundingClientRect();
  const headerGap = { x: Math.round(dotsBox.left + 10), y: Math.round(dotsBox.top + 2) };

  await openTagMenu();
  const blankTarget = await pressAt(panelBlank.x, panelBlank.y);
  check(!document.querySelector(".row-menu[role='menu']"), "点面板空白处关闭待办旗帜下拉菜单");
  check(collapses === 0, `旗帜下拉打开时点面板空白处不收起岛（${describe(blankTarget)}）`);

  const blankAgain = await pressAt(panelBlank.x, panelBlank.y);
  check(collapses === 1, `下拉关闭后再点面板空白处正常收起岛（${describe(blankAgain)}）`);
  collapses = 0;

  await openTagMenu();
  const collapseTarget = await pressAt(collapseSpot.x, collapseSpot.y);
  check(collapseTarget === find(".island__collapse-target"), `点到的是页头空白收起区（${describe(collapseTarget)}）`);
  check(!document.querySelector(".row-menu[role='menu']"), "点页头空白收起区关闭待办旗帜下拉菜单");
  check(collapses === 0, "旗帜下拉打开时点页头空白收起区不收起岛");

  await pressAt(collapseSpot.x, collapseSpot.y);
  check(collapses === 1, "下拉关闭后再点页头空白收起区正常收起岛");
  collapses = 0;

  await openTagMenu();
  const menuItems = [...document.querySelectorAll<HTMLButtonElement>(".row-menu [role='menuitem']")];
  const dateItemSpot = centerSpot(menuItems[0]);
  await pressAt(dateItemSpot.x, dateItemSpot.y);
  check(await until(() => document.querySelector(".todo-date-calendar[role='dialog']") && !document.querySelector(".row-menu[role='menu']")), "从旗帜菜单打开截止日期弹窗");

  await pressAt(panelBlank.x, panelBlank.y);
  check(!document.querySelector(".todo-date-calendar[role='dialog']"), "点面板空白处关闭截止日期弹窗");
  check(collapses === 0, "截止日期弹窗打开时点面板空白处不收起岛");

  await openTagMenu();
  const timeItem = [...document.querySelectorAll<HTMLButtonElement>(".row-menu [role='menuitem']")].find((item) => /定在几点|Set a time/.test(item.textContent ?? ""))!;
  timeItem.scrollIntoView({ block: "nearest" });
  const timeItemSpot = centerSpot(timeItem);
  await pressAt(timeItemSpot.x, timeItemSpot.y);
  check(await until(() => document.querySelector(".todo-date-calendar[role='dialog']")), "从旗帜菜单打开时间弹窗");

  const headerTarget = await pressAt(headerGap.x, headerGap.y);
  check(!document.querySelector(".todo-date-calendar[role='dialog']"), "点页头空白处关闭时间弹窗");
  check(collapses === 0, `时间弹窗打开时点页头空白处不收起岛（${describe(headerTarget)}）`);

  await pressAt(headerGap.x, headerGap.y);
  check(collapses === 1, "时间弹窗关闭后再点页头空白处正常收起岛");
  collapses = 0;

  await openTagMenu();
  await act(async () => {
    find<HTMLButtonElement>(".island__collapse-target")!.click();
  });
  check(collapses === 1, "键盘触发页头收起按钮仍直接收起岛");
  await act(async () => {
    document.body.dispatchEvent(new PointerEvent("pointerdown", { bubbles: true }));
  });
  collapses = 0;

  const firstDelete = () => find<HTMLButtonElement>("[data-todo-id='t1'] .todo-island-row__action--delete")!;
  const pressDelete = async () => {
    await act(async () => { firstDelete().focus(); });
    await pressAt(centerSpot(firstDelete()).x, centerSpot(firstDelete()).y);
  };
  await pressDelete();
  check(firstDelete().getAttribute("data-confirm-control") === "true" && deletedTodoIds.length === 0, "点击待办删除按钮进入原位确认态");

  await pressAt(panelBlank.x, panelBlank.y);
  check(!firstDelete().hasAttribute("data-confirm-control") && collapses === 0 && deletedTodoIds.length === 0, "待办确认删除态下点面板空白只退出确认态不收起岛");

  await pressAt(panelBlank.x, panelBlank.y);
  check(collapses === 1, "退出待办确认态后再点面板空白正常收起岛");
  collapses = 0;

  await pressDelete();
  await pressAt(collapseSpot.x, collapseSpot.y);
  check(!firstDelete().hasAttribute("data-confirm-control") && collapses === 0, "待办确认删除态下点页头空白收起区只退出确认态不收起岛");

  await pressDelete();
  await act(async () => {
    firstDelete().dispatchEvent(new KeyboardEvent("keydown", { key: "Escape", bubbles: true, cancelable: true }));
  });
  check(!firstDelete().hasAttribute("data-confirm-control") && collapses === 0, "待办确认删除态下按 Esc 只退出确认态不收起岛");

  await act(async () => {
    window.dispatchEvent(new KeyboardEvent("keydown", { key: "Escape", bubbles: true, cancelable: true }));
  });
  check(collapses === 1, "退出待办确认态后再按 Esc 正常收起岛");
  collapses = 0;
}

async function runChecks() {
  const textarea = () => find<HTMLTextAreaElement>(".translation-panel__pane--source textarea");
  check(await until(() => textarea() && find("#island-panel[aria-hidden='false']") && animationsDone(root), 4000), "展开的岛上是翻译页");
  check(await until(() => document.activeElement === textarea()), "打开翻译页时原文框拿到焦点");
  check(textarea()!.value === "" && find(".translation-panel__output")?.textContent === OUTPUT, "原文框是空的，结果卡片里有一段译文");

  const foot = find(".translation-panel__pane--source .translation-panel__foot")!;
  const footAt = footSpot(foot);
  textarea()!.blur();
  const footTarget = await pressAt(footAt.x, footAt.y);
  check(foot.contains(footTarget) && !footTarget.closest("button"), `原文框左下角点到的是底栏空处（${describe(footTarget)}）`);
  check(collapses === 0, "点原文框左下角的空处不收起岛");
  check(document.activeElement === textarea(), "点原文框左下角的空处把焦点给原文框");

  const result = find(".translation-panel__pane--result")!;
  const resultFoot = result.querySelector(".translation-panel__foot")!;
  const resultAt = footSpot(resultFoot);
  const resultTarget = await pressAt(resultAt.x, resultAt.y);
  check(resultTarget === resultFoot && getComputedStyle(resultTarget).cursor !== "text", `结果卡片左下角点到的是底栏空处，不是文字光标区（${describe(resultTarget)}）`);
  check(collapses === 0, "点结果卡片左下角的空处不收起岛");

  const source = find(".translation-panel__pane--source")!.getBoundingClientRect();
  const resultBox = result.getBoundingClientRect();
  const sideBySide = resultBox.left >= source.right;
  const gapX = Math.round(sideBySide ? (source.right + resultBox.left) / 2 : source.left + source.width / 2);
  const gapY = Math.round(sideBySide ? source.top + source.height / 2 : (source.bottom + resultBox.top) / 2);
  const gapTarget = await pressAt(gapX, gapY);
  check(gapTarget === find(".translation-panel__panes"), `两张卡片之间点到的是空隙（${describe(gapTarget)}）`);
  check(collapses === 1, "点两张卡片之间的空隙收起岛");

  const bar = find(".translation-panel__bar")!.getBoundingClientRect();
  const rowGapY = Math.round((bar.bottom + Math.min(source.top, resultBox.top)) / 2);
  const rowGapTarget = await pressAt(Math.round(source.left + 20), rowGapY);
  check(rowGapTarget === find(".translation-panel"), `工具条和卡片之间点到的是页面本身（${describe(rowGapTarget)}）`);
  check(collapses === 2, "点工具条和卡片之间的空隙收起岛");

  const assertTranslateButtonInside = (label: string) => {
    const paneBox = find(".translation-panel__pane--source")!.getBoundingClientRect();
    const buttonBox = find(".translation-panel__primary")!.getBoundingClientRect();
    check(
      buttonBox.width > 0
        && buttonBox.height > 0
        && buttonBox.left >= paneBox.left - 0.5
        && buttonBox.right <= paneBox.right + 0.5
        && buttonBox.top >= paneBox.top - 0.5
        && buttonBox.bottom <= paneBox.bottom + 0.5,
      `${label}下「翻译」按钮完全留在输入框边界内（button=${Math.round(buttonBox.right)}×${Math.round(buttonBox.bottom)}, pane=${Math.round(paneBox.right)}×${Math.round(paneBox.bottom)}）`,
    );
  };
  assertTranslateButtonInside("默认尺寸");
  const panelEl = find<HTMLElement>(".translation-panel")!;
  const prevWidth = panelEl.style.width;
  const prevHeight = panelEl.style.height;
  panelEl.style.width = "320px";
  panelEl.style.height = "190px";
  assertTranslateButtonInside("紧凑窄屏（320×190）");
  panelEl.style.width = prevWidth;
  panelEl.style.height = prevHeight;

  await runTranslationMenuChecks({ root, check, pressAt, centerSpot, getCollapses: () => collapses });
}

try {
  const todoRoot = createRoot(root);
  await act(async () => {
    todoRoot.render(<StrictMode><TodoIsland /></StrictMode>);
  });
  await runTodoOverlayChecks();
  await act(async () => {
    todoRoot.unmount();
  });
  await runBlankSubviewChecks({ root, features: FEATURES, check, pressAt, centerSpot, describe });
  await runCollapseOverlayChecks({
    root,
    features: FEATURES,
    todoProps: TODO_PROPS,
    check,
    pressAt,
    centerSpot,
    getIslandMenuCloseCalls: () => islandMenuCloseCalls,
  });
  saveTranslationHandoff("", OUTPUT);
  requestTranslationHandoffOpen();
  await act(async () => {
    createRoot(root).render(<StrictMode><Island /></StrictMode>);
  });
  await runChecks();
  results.textContent = `${messages.join("\n")}\n\n全部 ${messages.length} 项检查通过。`;
  results.dataset.result = "passed";
} catch (error) {
  results.textContent = `${messages.join("\n")}\nFAIL ${error instanceof Error ? error.message : String(error)}`;
  results.dataset.result = "failed";
  console.error(error);
}
