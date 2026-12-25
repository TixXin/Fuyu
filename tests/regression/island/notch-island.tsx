import { act, StrictMode, useEffect, useState, useSyncExternalStore, type CSSProperties } from "react";
import { createRoot } from "react-dom/client";
import { mockIPC } from "@tauri-apps/api/mocks";
import "../../../src/desktop/ui/styles/tokens.css";
import "../../../src/desktop/ui/windows/island/IslandApp";
import { IslandShell } from "../../../src/desktop/ui/windows/island/IslandShell";
import { applyIslandNotch, notchExpandedExtra, notchFittedWidth, notchPanelWidth, useNotchWingNeed } from "../../../src/desktop/ui/windows/island/notch";
import type { IslandNotch } from "../../../src/desktop/ui/windows/island/api";
import type { PluginNotificationsController } from "../../../src/desktop/ui/features/messages/island/usePluginNotifications";
import { useQQNotifications } from "../../../src/desktop/ui/features/messages/qq-notifications/QQNotifications";
import { useWeChatReminders } from "../../../src/desktop/ui/features/messages/wechat/WeChatReminders";
import { useMail } from "../../../src/desktop/ui/features/messages/mail/MailPanel";
import type { LevelChange } from "../../../src/desktop/ui/features/system-levels/api";
import type { DeviceAlert } from "../../../src/desktop/ui/features/device-events/api";
import type { MessagePreview } from "../../../src/desktop/ui/features/messages/messagePreview";
import { useFixtureLines } from "../shared/islandLines";
import type { AgentNoticeNotch } from "../../../src/desktop/ui/features/agent-status/agentSettings";
import { AgentSessionsPanel } from "../../../src/desktop/ui/features/agent-status/AgentSessionsPanel";
import { sessionKey } from "../../../src/desktop/ui/features/agent-status/unseen";
import type { AgentSessionSummary } from "../../../src/desktop/ui/features/agent-status/api";
import type { AgentApprovals } from "../../../src/desktop/ui/features/agent-status/approvals/useAgentApprovals";
import { permission, SESSIONS } from "../agent/agentNoticeGallery";
import { windowSlots } from "../../../src/desktop/ui/features/plugin-kernel/slots";
import { mirrorDiffers } from "./mirrorCheck";
import { checkLightDrag } from "./lightDragChecks";
import { checkNotchText } from "./notchTextChecks";
import { checkPillOverflow } from "./pillOverflowChecks";
import { steady, until } from "../shared/pollUntil";
import { collapsedFit } from "../../../src/desktop/ui/windows/island/collapsedFitStore";
import { islandSpotlight, SPOTLIGHT_ANIMATION } from "../../../src/desktop/ui/features/plugin-kernel/islandSpotlight";
import type { CollapsedPlacement } from "../../../src/desktop/ui/lib/settings/collapsedItems";
import type { IslandPage } from "../../../src/desktop/ui/windows/island/types";

Object.assign(globalThis, { isTauri: true, IS_REACT_ACT_ENVIRONMENT: true });
const params = new URLSearchParams(location.search);
const automated = params.has("test");
const demoStack = automated ? null : (params.get("stack") as AgentNoticeNotch | null);
type NoticeCard = "session" | "approval" | "pile";
const demoCard = (params.get("card") as NoticeCard | null) ?? "session";
const NO_PLUGIN_NOTIFICATIONS: PluginNotificationsController = { notification: null, dismiss: () => {}, runAction: () => {}, post: () => {} };
const NOTCH: IslandNotch = { width: 200, height: 32 };
const overflowRects: unknown[] = [];
const openedPages: IslandPage[] = [];
let drags = 0;
const changedPages: IslandPage[] = [];
const last = <T,>(list: readonly T[]) => list[list.length - 1];
mockIPC((command, payload) => {
  if (command === "list_plugin_views") return { views: [], status: [] };
  if (command === "get_qq_mail_state") return [];
  if (command === "set_island_overflow_rect") overflowRects.push((payload as { rect: unknown }).rect);
}, { shouldMockEvents: true });

const registry = windowSlots("island");
const ClocksPage = () => <div>clocks page</div>;
let clockWidth = 44;
const clockWidthListeners = new Set<() => void>();
const subscribeClockWidth = (listener: () => void) => (clockWidthListeners.add(listener), () => { clockWidthListeners.delete(listener); });
const setClockWidth = (next: number) => { clockWidth = next; clockWidthListeners.forEach((listener) => listener()); };
const clockChip = (city: string, asyncMount = false) => function ClockChip() {
  const width = useSyncExternalStore(subscribeClockWidth, () => clockWidth);
  const [ready, setReady] = useState(!asyncMount);
  useEffect(() => {
    if (!asyncMount) return;
    const timer = setTimeout(() => setReady(true), 15);
    return () => clearTimeout(timer);
  }, []);
  if (!ready) return null;
  return <span className="test-clock-chip" style={{ display: "inline-block", width, whiteSpace: "nowrap", fontSize: 12 }}>{city}</span>;
};
function addClocks(asyncMount = false) {
  const removers: (() => void)[] = [];
  for (const [index, city] of ["TYO", "LON", "NYC", "SYD", "PAR"].entries()) {
    const owner = `@test/clock-${index + 1}-${city.toLowerCase()}`;
    const page = index === 4 ? undefined : `clock-page-${city}`;
    if (page) removers.push(registry.add("island.page/v1", { id: page, component: ClocksPage, title: city }, owner, { external: true }));
    removers.push(registry.add("island.collapsed/v1", { id: `clock-${index + 1}`, opens: page, label: { "zh-CN": `时钟 ${city}`, en: `Clock ${city}` }, component: clockChip(city, asyncMount) }, owner, { external: true }));
  }
  return () => removers.forEach((remove) => remove());
}

type State = { notch: IslandNotch | null; tucked: boolean; peek: string | null; expanded: boolean; level: LevelChange | null; device: DeviceAlert | null; preview: MessagePreview | null; popup: boolean; stack: AgentNoticeNotch | null; card: NoticeCard; more: boolean; wing: number; text: boolean; todo: string };
let change: (next: Partial<State>) => void;

function Fixture() {
  const [state, setState] = useState<State>({ notch: NOTCH, tucked: false, peek: null, expanded: Boolean(demoStack), level: null, device: null, preview: null, popup: Boolean(demoStack), stack: demoStack, card: demoCard, more: true, wing: Number(params.get("wing")) || 100, text: params.has("text"), todo: "写周报和整理会议记录" });
  change = (next) => setState((current) => ({ ...current, ...next }));
  const qq = useQQNotifications(true);
  const wechat = useWeChatReminders(true);
  const qqMail = useMail(true);
  const fitWidth = useSyncExternalStore(collapsedFit.subscribe, collapsedFit.total);
  const wingNeed = useNotchWingNeed();
  const width = notchFittedWidth(Math.min(520, 300 + fitWidth), state.notch, 1, Boolean(state.level || state.device), Math.max(state.wing, wingNeed ?? 0));
  useFixtureLines({ messages: { qq: qq, wechat: wechat, mail: qqMail, plugin: NO_PLUGIN_NOTIFICATIONS, preview: state.preview }, agents: 0, status: { state: "idle", label: "AI Agent 空闲或已完成" }, barText: !state.notch, todoTitle: state.todo, translationPeek: state.peek, levelPopup: state.level, deviceAlert: state.device });
  return <div className="stage" style={{ "--collapsed-island-width": `${width}px`, "--island-scale": 1, "--island-collapsed-scale": 1, "--island-expanded-scale": 1, "--expanded-island-width": `${state.popup ? notchPanelWidth(400, state.notch, 1, true) : notchPanelWidth(560, state.notch, 1, false)}px`, "--expanded-island-height": "306px" } as CSSProperties}>
    <IslandShell
      mode={state.expanded ? "expanded" : "collapsed"} page={state.popup ? "agents" : "todo"} popup={state.popup} isTucked={state.tucked} isDetached={false} showTitle={false}
      showCollapsedText={!state.notch} appearanceMode="classic" nativeGlassState="disabled"
      features={{ todo: true, music: true, clipboard: true, shelf: true, qq: true, wechat: true, qqMail: true, agents: true, translation: true, calendar: true, screenshots: true } as never}
      onOpenPage={(page) => openedPages.push(page)} overflowMore={state.more} notchWingMax={state.wing} notchText={state.text}
      onPageChange={(page) => changedPages.push(page)} onWindowDragStart={() => { drags += 1; }} onCollapse={() => {}}
      onResetPosition={() => {}} minimizesToTray onMinimize={() => {}} onOpenSettings={() => {}} onOpenTranslator={() => {}} onTuck={() => {}} onReveal={() => {}} pageDigitModifiers="Alt" hoverSwitchPage={false} hoverSwitchDelayMs={0}>
      {state.stack ? <NoticeStack notch={state.stack} card={state.card} /> : <span>待办清单</span>}
    </IslandShell>
  </div>;
}

const noticeOf = (session: AgentSessionSummary) => ({ key: sessionKey(session), kind: "completed" as const, session });
const REVEAL = { ...noticeOf(SESSIONS.needs), rowHeight: 78, measure: () => {} };
const PILED = [SESSIONS.needs, SESSIONS.working, SESSIONS.yourTurn, SESSIONS.done, SESSIONS.failed];
const APPROVAL: AgentApprovals = { current: permission, queued: 0, decide: () => {}, cardHeight: 0, measure: () => {} };
function NoticeStack({ notch, card }: { notch: AgentNoticeNotch; card: NoticeCard }) {
  if (card === "approval") return <AgentSessionsPanel sessions={[SESSIONS.needs]} hostDisplay="off" approvals={APPROVAL} notch={notch} />;
  if (card === "pile") return <AgentSessionsPanel sessions={PILED} hostDisplay="off" reveal={REVEAL} stack={PILED.map(noticeOf)} stackMode="wings" notch={notch} />;
  return <AgentSessionsPanel sessions={[SESSIONS.needs]} hostDisplay="off" reveal={REVEAL} notch={notch} />;
}

const messages: string[] = [];
function check(condition: unknown, label: string) {
  if (!condition) throw new Error(label);
  messages.push(`PASS ${label}`);
}
const island = () => document.querySelector<HTMLElement>(".island")!;
const bar = () => document.querySelector<HTMLElement>(".island__collapsed")!;
const box = (element: Element) => element.getBoundingClientRect();
const hit = (element: Element) => document.elementFromPoint(box(element).left + box(element).width / 2, box(element).top + box(element).height / 2);
const set = (next: Partial<State>) => act(async () => {
  if (next.notch !== undefined) applyIslandNotch(next.notch);
  change(next);
});
const settleTransitions = () => act(async () => { await new Promise((resolve) => setTimeout(resolve, 900)); });
const results = document.getElementById("results")!;

async function runChecks() {
  try {
    await set({ notch: NOTCH });
    await settleTransitions();
    const gap = bar().querySelector<HTMLElement>(".island__notch-gap");
    check(gap, "贴合刘海时收起条中间有刘海空位");
    const shell = box(island());
    const hole = box(gap!);
    check(Math.abs(hole.left + hole.width / 2 - (shell.left + shell.width / 2)) < 1, "刘海空位正好在岛的正中");
    check(Math.abs(hole.width - NOTCH.width) < 1, "空位和刘海一样宽");
    check(Math.abs(shell.height - NOTCH.height) < 1, "岛的高度等于刘海高");
    check(getComputedStyle(island()).backgroundColor === "rgb(0, 0, 0)", "收起的岛是纯黑的");
    check(!bar().querySelector(".island__active-task, .island__notch-drop"), "平时贴合刘海的岛只放图标，不放待办文字");
    check(bar().querySelector(".island__notch-wing--left .island__pulse"), "状态灯在刘海左边");
    check(bar().scrollWidth <= bar().clientWidth + 1, "两翼的内容不撑出收起条");
    check(notchFittedWidth(280, NOTCH, 1) === NOTCH.width + 112 && notchFittedWidth(300, NOTCH, 1) === NOTCH.width + 152 && notchFittedWidth(520, NOTCH, 1) === NOTCH.width + 200,
      "两翼没有文字时每侧 56，按内容加宽，最多 100，岛不会比原来宽太多");
    check(notchExpandedExtra(NOTCH, 1, true) === NOTCH.height && notchExpandedExtra(NOTCH, 1, false) === 0 && notchExpandedExtra(null, 1, true) === 0,
      "弹出卡片按刘海加高；展开页的标签栏放进刘海两边，不用加高");
    await set({ expanded: true });
    await settleTransitions();
    const header = document.querySelector<HTMLElement>(".island__header")!;
    const start = box(document.querySelector(".island__header-start")!);
    const actions = box(document.querySelector(".window-actions:not(.window-actions--lead)")!);
    const notchLeft = box(island()).left + (box(island()).width - NOTCH.width) / 2;
    check(Math.abs(box(header).top - box(island()).top) < 1 && Math.abs(box(header).height - NOTCH.height) < 1, "展开页的标签栏和刘海在同一条上，一样高");
    check(start.right <= notchLeft + 0.5 && actions.left >= notchLeft + NOTCH.width - 0.5, "页面图标在刘海左边，按钮在刘海右边，都不压到刘海");
    check(header.scrollWidth <= header.clientWidth + 1 && start.left >= box(island()).left && actions.right <= box(island()).right, "所有页面都开着时也放得下");
    const tabs = [...document.querySelectorAll<HTMLElement>(".island__header-start button")].map(box);
    check(tabs.length > 3 && tabs.every((tab, i) => i === 0 || tab.left >= tabs[i - 1].right - 0.5), "刘海左边的页面图标一个挨一个，不叠在一起");
    let removeExpandedClocks = () => {};
    await act(async () => { removeExpandedClocks = addClocks(); });
    await settleTransitions();
    const headerMore = document.querySelector<HTMLButtonElement>(".island__header-more");
    check(headerMore && box(headerMore).right <= notchLeft + 0.5, "页面多到刘海左翼放不下时收进「··· +N」按钮，不压刘海、不横向滚动");
    await act(async () => { headerMore!.click(); });
    const moreMenu = document.querySelector<HTMLElement>(".island-header-more-menu");
    const moreItems = [...(moreMenu?.querySelectorAll<HTMLButtonElement>(".island-header-more-menu__item") ?? [])];
    check(moreMenu && moreItems.length >= 2 && box(moreMenu).top >= box(header).bottom && box(moreMenu).bottom <= box(island()).bottom - 4, "点「··· +N」弹出隐藏页面菜单，列出放不下的页面且不探出展开面板底部");
    const pickedPage = moreItems[0]!.dataset.page;
    await act(async () => { moreItems[0]!.click(); });
    check(!document.querySelector(".island-header-more-menu") && last(changedPages) === pickedPage, "在菜单里点一项后切换到对应页面并收起菜单");
    await act(async () => { headerMore!.click(); });
    await set({ expanded: false });
    check(!document.querySelector(".island-header-more-menu"), "岛屿收起时隐藏页面菜单随之关闭，不悬空留着");
    await set({ expanded: true });
    await settleTransitions();
    await act(async () => { removeExpandedClocks(); });
    await settleTransitions();
    check(!document.querySelector(".island__header-more"), "页面少了以后「··· +N」消失");
    const rightButtons = [...document.querySelectorAll<HTMLElement>(".window-actions:not(.window-actions--lead) button")].map(box);
    check(!document.querySelector(".window-actions--lead") && rightButtons.length >= 1 && rightButtons.every((button) => button.left >= notchLeft + NOTCH.width - 0.5 && button.right <= box(island()).right + 0.5), "设置等操作按钮挪到刘海右边，左边只放页面图标");
    await set({ popup: true });
    await settleTransitions();
    const band = document.querySelector<HTMLElement>(".island__notch-band");
    const label = document.querySelector<HTMLElement>(".island__notch-band-label");
    const close = document.querySelector<HTMLElement>(".island__notch-band-close");
    const popupNotchLeft = box(island()).left + (box(island()).width - NOTCH.width) / 2;
    check(band && Math.abs(box(band).top - box(island()).top) < 1 && Math.abs(box(band).height - NOTCH.height) < 1, "弹出卡片：刘海两边有一条标题带，和刘海一样高");
    check(label?.textContent === "AI Agent" && label.scrollWidth <= label.clientWidth + 1 && box(label).right <= popupNotchLeft + 0.5, "刘海左边写着是哪类弹出，放得下、不压刘海");
    check(close && box(close).left >= popupNotchLeft + NOTCH.width - 0.5 && box(close).right <= box(island()).right, "刘海右边是关闭按钮");
    check(!document.querySelector(".island--popup .island__header") || getComputedStyle(document.querySelector(".island--popup .island__header")!).display === "none", "弹出时不显示页面标签栏");
    await set({ stack: "band" });
    await settleTransitions();
    const wings = document.querySelector<HTMLElement>(".agent-notice-stack__notch")!;
    const bandLeft = box(wings.querySelector(".agent-notice-stack__wing--left")!);
    const bandRight = wings.querySelector<HTMLElement>(".agent-notice-stack__wing--right")!;
    check(Math.abs(box(wings).top - box(island()).top) < 1 && Math.abs(box(wings).height - NOTCH.height) < 1, "Agent 通知（两翼标题带）：刘海两边那一条和刘海一样高");
    check(getComputedStyle(document.querySelector(".island__notch-band")!).display === "none", "两翼标题带接管刘海那一条，不再画「AI Agent」和关闭按钮");
    check(wings.querySelector(".agent-notice-stack__wing--left .agent-provider-icon") && bandLeft.right <= popupNotchLeft + 0.5, "左翼是会话图标和状态环，不压刘海");
    check(bandRight.textContent === "等你确认" && box(bandRight).left >= popupNotchLeft + NOTCH.width - 0.5 && box(bandRight).right <= box(island()).right, "右翼是状态字，不压刘海、不出岛");
    check(!wings.querySelector(".agent-notice-stack__camera")?.childElementCount, "摄像头那一段不放东西");
    check(wings.contains(hit(wings.querySelector(".agent-provider-icon")!)) && wings.contains(hit(bandRight.querySelector(".agent-notice-stack__state")!)), "两翼在真面板里看得见，没被面板或列表裁掉");
    check(getComputedStyle(document.querySelector(".agent-notice__icon")!).display === "none", "卡片里不再重复图标");
    check(box(document.querySelector(".agent-notice")!).top >= box(island()).top + NOTCH.height - 0.5, "卡片在刘海下面");
    await set({ card: "approval" });
    await settleTransitions();
    const approvalWings = document.querySelector<HTMLElement>(".agent-notice-stack__notch")!;
    const approvalState = approvalWings.querySelector<HTMLElement>(".agent-notice-stack__state")!;
    check(document.querySelector(".agent-approval") && Math.abs(box(approvalWings).top - box(island()).top) < 1, "审批卡：刘海两边同样有两翼标题带");
    check(approvalWings.contains(hit(approvalWings.querySelector(".agent-provider-icon")!)) && approvalState.textContent === "等你确认" && approvalWings.contains(hit(approvalState)), "审批卡的两翼看得见：左边是发起审批的 Agent 图标，右边是「等你确认」");
    check(box(document.querySelector(".agent-approval")!).top >= box(island()).top + NOTCH.height - 0.5, "审批卡在刘海下面");
    check(document.querySelector(".agent-approval .agent-notice__headline")?.textContent === "Bash", "两翼已写「等你确认」时卡片标题只留工具名，不再重复状态句");
    const allowBtn = [...document.querySelectorAll<HTMLElement>(".agent-approval .agent-notice__button")].find((button) => button.textContent?.includes("允许"));
    check(allowBtn && box(allowBtn).bottom <= box(island()).bottom + 0.5, "审批按钮完整露在岛内，不被底部裁切");
    await set({ card: "pile" });
    await settleTransitions();
    const pileWing = document.querySelector<HTMLElement>(".agent-notice-stack__notch .agent-notice-stack__wing--left")!;
    const piled = [...pileWing.querySelectorAll<HTMLElement>(".agent-provider-icon")];
    const extra = pileWing.querySelector<HTMLElement>(".agent-notice-stack__extra");
    check(piled.length === 2 && extra?.textContent === "+3", "图标堆：五个会话时左翼只叠两个图标，其余写成 +3");
    check(pileWing.scrollWidth <= pileWing.clientWidth + 1 && box(extra!).right <= popupNotchLeft + 0.5, "图标堆在左翼里放得下，不压刘海");
    check(piled.every((icon) => pileWing.contains(hit(icon))) && pileWing.contains(hit(extra!)), "图标堆的每个图标和 +3 都看得见");
    await set({ card: "session", stack: "below" });
    await settleTransitions();
    check(!document.querySelector(".agent-notice-stack__notch") && getComputedStyle(document.querySelector(".island__notch-band")!).display !== "none", "Agent 通知（卡片在刘海下面）：刘海那一条照旧");
    check(getComputedStyle(document.querySelector(".agent-notice__icon")!).display !== "none" && box(document.querySelector(".agent-notice")!).top >= box(island()).top + NOTCH.height - 0.5, "卡片整个在刘海下面，带着自己的图标");
    await set({ stack: null, popup: false, expanded: false });
    await settleTransitions();

    check(!document.querySelector(".island__more-chip") && [...document.querySelectorAll(".island__bar-unit")].every((unit) => getComputedStyle(unit).display === "contents"), "项目都放得下时没有「+N」，每一项的外壳不占位置");
    let removeClocks = () => {};
    await act(async () => { removeClocks = addClocks(); });
    await settleTransitions();
    const CITIES = ["TYO", "LON", "NYC", "SYD", "PAR"];
    const clocksShown = () => [...bar().querySelectorAll<HTMLElement>(".test-clock-chip")];
    const chip = () => bar().querySelector<HTMLButtonElement>(".island__more-chip");
    const whole = (clock: HTMLElement) => {
      const wing = box(clock.closest(".island__notch-wing")!);
      return Math.abs(box(clock.closest(".island__collapsed-fit")!).width - 44) < 1.5 && box(clock).left >= wing.left - 0.5 && box(clock).right <= wing.right + 0.5;
    };
    const shownCities = clocksShown().map((clock) => clock.textContent ?? "").sort((a, b) => CITIES.indexOf(a) - CITIES.indexOf(b));
    check(shownCities.length >= 1 && shownCities.length < 5 && shownCities.join() === CITIES.slice(0, shownCities.length).join(), "两翼放不下五个时钟时，按清单顺序留下前面的");
    check(chip()?.textContent === `+${5 - shownCities.length}`, "其余的收进「+N」，N 是收起来的个数");
    check(clocksShown().every(whole) && !bar().querySelector(".island__collapsed-fit[data-clipped]"), "留下的项目完整显示在两翼里，没有被挤扁");
    const wingItems = (side: string) => [...bar().querySelectorAll(`.island__notch-wing--${side} :is(.island__pulse, .test-clock-chip)`)].map((item) => item.textContent || "light");
    check(wingItems("left").join() === "light,TYO" && wingItems("right").length >= 2 && wingItems("right")[0] === "LON", `刘海两侧各至少两项：左翼只有状态灯时，右翼最靠刘海的时钟挪到左翼最后，顺序不乱（${wingItems("left")} | ${wingItems("right")}）`);
    const gapBox = box(bar().querySelector(".island__notch-gap")!);
    check(box(chip()!).right <= gapBox.left + 0.5 || box(chip()!).left >= gapBox.right - 0.5, "「+N」不压刘海");
    check(box(chip()!).left >= box(island()).left && box(chip()!).right <= box(island()).right && chip() === hit(chip()!), "「+N」在岛上看得见、点得到");
    const { arrangeCollapsedItems, saveCollapsedPlacements, setCollapsedItemShelf } = await import("../../../src/desktop/ui/lib/settings/collapsedItems");
    const CLOCK_ITEMS = ["status-light", "clock-1", "clock-2", "clock-3", "clock-4", "clock-5"];
    const saveLayout = (placements: CollapsedPlacement[]) => act(async () => {
      saveCollapsedPlacements(placements);
      window.dispatchEvent(new StorageEvent("storage", { key: "fuyu-collapsed-items" }));
    });
    const keepInPanel = (id: string | null) => saveLayout(id ? setCollapsedItemShelf(arrangeCollapsedItems(CLOCK_ITEMS, []), id, true) : []);
    await saveLayout(arrangeCollapsedItems(CLOCK_ITEMS, []));
    const spotlit = () => [...bar().querySelectorAll<HTMLElement>("[data-spotlight]")].filter((element) => getComputedStyle(element).animationName === SPOTLIGHT_ANIMATION);
    await act(async () => islandSpotlight.request("@test/clock-5-par"));
    check(spotlit().length === 1 && spotlit()[0] === chip(), "刚装的插件那一格被收进「+N」时，亮的是「+N」");
    await act(async () => islandSpotlight.request("@test/clock-1-tyo"));
    check(spotlit().length === 1 && spotlit()[0] === clocksShown().find((clock) => clock.textContent === "TYO")?.closest(".island__collapsed-fit"), "它那一格在岛上时亮的是那一格，「+N」不亮");
    await act(async () => islandSpotlight.end("@test/clock-1-tyo"));
    await saveLayout([]);
    await act(async () => islandSpotlight.request("@test/clock-5-par"));
    check(localStorage.getItem("fuyu-collapsed-items")?.includes('"items":[{"id":"clock-5","zone":"left"}]'), "新装插件的项目还没摆过、左侧项目更少时，只把它记到左侧，别的项目不记");
    await act(async () => islandSpotlight.end("@test/clock-5-par"));
    await saveLayout([]);
    await settleTransitions();
    await act(async () => { chip()!.click(); });
    const panel = () => document.querySelector<HTMLElement>(".island-more-panel");
    const rowNames = () => [...(panel()?.querySelectorAll(".island-more-panel__row") ?? [])].map((row) => row.textContent);
    check(panel() && box(panel()!).top >= box(island()).bottom && rowNames().join() === ["TYO", "LON", "NYC", "SYD", "PAR"].slice(shownCities.length).map((city) => `时钟 ${city}`).join(), "点「+N」在岛下面出小面板，按顺序列出收起来的项目的名字");
    check(chip()?.getAttribute("aria-expanded") === "true" && last(overflowRects) !== null && (last(overflowRects) as { width: number }).width > 0, "小面板的位置报给原生层，算进可点击区域");
    check(panel()!.querySelector("span.island-more-panel__row")?.textContent === "时钟 PAR", "没有页面的项目只列名字，不做成按钮");
    await act(async () => { panel()!.querySelector<HTMLButtonElement>("button.island-more-panel__row")!.click(); });
    check(last(openedPages) === `clock-page-${["TYO", "LON", "NYC", "SYD", "PAR"][shownCities.length]}` && !panel() && last(overflowRects) === null, "点一项打开它的页面，小面板收起，点击区域撤掉");
    await act(async () => { chip()!.click(); });
    await act(async () => { panel()!.dispatchEvent(new KeyboardEvent("keydown", { key: "Escape", bubbles: true })); });
    check(!panel() && document.activeElement === chip(), "Esc 收起小面板，焦点回到「+N」");
    await set({ more: false });
    await settleTransitions();
    check(!chip() && clocksShown().length === 5, "设置里关掉后不收进「+N」，回到原来的排法");
    await set({ more: true });
    await settleTransitions();
    check(chip()?.textContent === `+${5 - shownCities.length}`, "再打开设置，「+N」回来");
    await set({ wing: 170 });
    await settleTransitions();
    const wideShown = clocksShown().length;
    check(wideShown > shownCities.length && chip()?.textContent === (wideShown === 5 ? undefined : `+${5 - wideShown}`) && clocksShown().every(whole) && !bar().querySelector(".island__collapsed-fit[data-clipped]"), "两翼最宽调到 170 后能多放几个，留下的仍然完整");
    check(bar().querySelector(".island__notch-wing--left .test-clock-chip") && bar().querySelector(".island__notch-wing--right .test-clock-chip"), "右翼放不下的时钟先借左翼的空位，两边都满了才收进「+N」");
    check(JSON.parse(localStorage.getItem("fuyu-collapsed-overflow") ?? "[]").length === 5 - wideShown, "放不下的项目记给设置窗口，清单里好标出来");
    const notchMirror = await mirrorDiffers();
    check(notchMirror === null, `刘海形态：设置窗口照岛发来的内容画出的镜像，每个元素的位置、大小和颜色都和真岛一样（${notchMirror}）`);
    await set({ wing: 100 });
    await settleTransitions();
    await keepInPanel("clock-1");
    await settleTransitions();
    await act(async () => { chip()!.click(); });
    check(clocksShown()[0]?.textContent === "LON" && rowNames()[0] === "时钟 TYO" && rowNames().length === 5 - clocksShown().length, "清单里收进小面板的项目不上岛，排在小面板里它原来的位置");
    await act(async () => { chip()!.click(); });
    await act(async () => { removeClocks(); });
    await settleTransitions();
    check(!document.querySelector(".island__more-chip"), "收进小面板的项目不在了，「+N」也不留");
    await keepInPanel(null);
    await act(async () => { removeClocks = addClocks(); });
    await settleTransitions();
    await keepInPanel("clock-2");
    await set({ notch: null });
    await settleTransitions();
    const endChip = bar().querySelector<HTMLButtonElement>(".island__more-chip");
    check(endChip?.textContent === "+1" && clocksShown().map((clock) => clock.textContent).join() === "TYO,NYC,SYD,PAR" && box(endChip!).left >= box(clocksShown()[3]).right - 0.5 && box(endChip!).right <= box(island()).right, "没有刘海时，收进小面板的项目也有「+N」，排在最右");
    await act(async () => { endChip!.click(); });
    check(rowNames().join() === "时钟 LON" && box(panel()!).top >= box(island()).bottom, "没有刘海时点「+N」同样在岛下面出小面板");
    await act(async () => { endChip!.click(); });
    await keepInPanel(null);
    await checkPillOverflow({ check, set, widen: (px) => act(async () => setClockWidth(px)), settle: settleTransitions, island, bar, clocks: clocksShown, openPanelNames: async () => {
      await act(async () => { bar().querySelector<HTMLButtonElement>(".island__more-chip")!.click(); });
      const names = rowNames();
      await act(async () => { bar().querySelector<HTMLButtonElement>(".island__more-chip")!.click(); });
      return names;
    } });
    await set({ notch: NOTCH });
    await settleTransitions();
    await act(async () => { removeClocks(); });
    await settleTransitions();
    await act(async () => { removeClocks = addClocks(true); });
    const layoutNote = () => `${clocksShown().map((clock) => `${clock.textContent}${clock.closest(".island__notch-wing--left") ? "左" : "右"}${Math.round(box(clock.closest(".island__collapsed-fit")!).width * 10) / 10}${whole(clock) ? "" : "挤扁"}`).join(" ")}；被裁 ${bar().querySelectorAll(".island__collapsed-fit[data-clipped]").length} 格；「+N」${chip()?.textContent ?? "没有"}`;
    const accounted = () => clocksShown().length >= 1 && clocksShown().length + Number(chip()?.textContent?.slice(1) ?? 0) === 5;
    await until(steady(layoutNote, accounted));
    check(accounted() && clocksShown().every(whole) && !bar().querySelector(".island__collapsed-fit[data-clipped]") && Boolean(chip()), `异步挂起加载的插件在刘海两翼迁移时稳定收进「+N」，不闪不挤扁（${layoutNote()}）`);
    await act(async () => { removeClocks(); });
    await settleTransitions();
    check(!document.querySelector(".island__more-chip") && Math.abs(box(island()).height - NOTCH.height) < 1, "项目少了以后「+N」消失，收起条回到原来的排法");

    await set({ peek: "notch 刘海" });
    await settleTransitions();
    const drop = bar().querySelector<HTMLElement>(".island__notch-drop");
    check(drop && drop.textContent?.includes("notch 刘海"), "有提示时往下多长出一行，提示放在这一行里");
    check(box(drop!).top >= box(island()).top + NOTCH.height - 0.5 && Math.abs(box(island()).height - (NOTCH.height + 38)) < 1, "这一行在刘海下面，岛加高一行");
    check(box(drop!).bottom <= box(island()).bottom + 0.5, "提示不出岛");
    await set({ peek: null, preview: { source: "wechat", title: "李四", body: "新版设计稿放在共享盘了", chat: "产品群", receivedAt: Date.now() } });
    await settleTransitions();
    check(bar().querySelector(".island__notch-wing--left .message-source-icon, .island__notch-wing--left img"), "微信消息：刘海左边是微信图标");
    check(bar().querySelector(".island__notch-wing--right")?.textContent?.trim() === "李四", "刘海右边是发消息的人");
    const body = bar().querySelector(".island__notch-drop")?.textContent ?? "";
    check(body.includes("新版设计稿放在共享盘了") && !body.includes("李四"), "刘海下面那一行只放正文，不重复名字");
    check(box(bar().querySelector(".island__notch-drop")!).top >= box(island()).top + NOTCH.height - 0.5, "正文在刘海下面");
    await set({ preview: null });
    await settleTransitions();
    check(!bar().querySelector(".island__notch-drop") && Math.abs(box(island()).height - NOTCH.height) < 1, "提示结束后岛缩回刘海高");

    await set({ level: { kind: "volume", level: 0.45, muted: false } });
    await settleTransitions();
    const leftWing = bar().querySelector(".island__notch-wing--left")!;
    const rightWing = bar().querySelector(".island__notch-wing--right")!;
    check(leftWing.querySelector(".notch-alert__icon .level-popup__icon") && !leftWing.querySelector(".island__pulse"), "音量提示：刘海左边换成喇叭图标");
    check(rightWing.querySelector(".level-popup__track") && rightWing.textContent?.includes("45"), "音量提示：刘海右边是进度条和数字");
    check(!bar().querySelector(".island__notch-drop") && Math.abs(box(island()).height - NOTCH.height) < 1, "短提示不往下长");
    check(box(rightWing.querySelector(".level-popup")!).right <= box(island()).right && box(leftWing).right <= box(island()).left + (box(island()).width - NOTCH.width) / 2 + 0.5, "两边的内容不出岛、不压刘海");
    await set({ level: null, device: { kind: "batteryLow", name: "AirPods Pro", battery: 10 } });
    await settleTransitions();
    check(bar().querySelector(".island__notch-wing--left .device-alert--warn") && bar().querySelector(".island__notch-wing--right")?.textContent?.trim() === "10%", "低电量：左边电池图标，右边 10%");
    check(bar().querySelector(".island__notch-wing--right [role=status]")?.getAttribute("aria-label")?.includes("AirPods Pro"), "读屏仍读完整的一句");
    await set({ device: null });
    await settleTransitions();
    check(bar().querySelector(".island__notch-wing--left .island__pulse"), "提示结束后刘海左边换回状态灯");
    await checkLightDrag({ check, bar, seen: () => ({ drags, opens: openedPages.length }) }, ".island__pulse", "刘海左边的状态灯");
    await checkNotchText({ check, set, settle: settleTransitions, island, bar, chip, panel, opened: () => last(openedPages), notchHeight: NOTCH.height });
    await set({ tucked: true });
    await settleTransitions();
    check(Math.abs(box(island()).width - (NOTCH.width - 4)) < 1 && Math.abs(box(island()).height - NOTCH.height) < 1, "贴边收起时缩成比刘海略窄的黑块");
    check(getComputedStyle(island(), "::before").opacity === "0", "收进刘海时不画上缘两侧的弧");
    await set({ notch: null, tucked: false });
    await settleTransitions();
    check(!bar().querySelector(".island__notch-gap, .island__notch-wing"), "不贴合刘海时收起条照旧");
    check(Math.abs(box(island()).height - 38) < 1, "不贴合刘海时高度回到 38");
    const pillMirror = await mirrorDiffers();
    check(pillMirror === null, `普通形态：镜像同样和真岛逐个元素对得上（${pillMirror}）`);

    results.textContent = `${messages.join("\n")}\n\n全部 ${messages.length} 项检查通过。`;
    results.dataset.result = "passed";
  } catch (error) {
    results.textContent = `${messages.join("\n")}\nFAIL ${String(error)}`;
    results.dataset.result = "failed";
    console.error(error);
  }
}

applyIslandNotch(NOTCH);
await act(async () => { createRoot(document.getElementById("fixture")!).render(<StrictMode><Fixture /></StrictMode>); });
if (automated) await runChecks();
else {
  Object.assign(globalThis, { IS_REACT_ACT_ENVIRONMENT: false });
  if (params.has("clocks")) addClocks();
  results.textContent = "演示：贴合刘海的收起岛（刘海 200×32）。加 ?test=1 运行检查。";
}
