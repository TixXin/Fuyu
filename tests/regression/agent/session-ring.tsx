import { act, StrictMode, type CSSProperties } from "react";
import { createRoot, type Root } from "react-dom/client";
import { mockIPC } from "@tauri-apps/api/mocks";
import "../../../src/desktop/ui/styles/tokens.css";
import "../../../src/desktop/ui/windows/island/IslandApp";
import { IslandShell } from "../../../src/desktop/ui/windows/island/IslandShell";
import { useLatestMessagePreview } from "../../../src/desktop/ui/features/messages/island/useLatestMessagePreview";
import type { PluginNotificationsController } from "../../../src/desktop/ui/features/messages/island/usePluginNotifications";

const NO_PLUGIN_NOTIFICATIONS: PluginNotificationsController = { notification: null, dismiss: () => {}, runAction: () => {}, post: () => {} };
import { useCollapsedGauges } from "../../../src/desktop/ui/windows/island/useCollapsedGauges";
import { useCenterDecor } from "../../../src/desktop/ui/features/center-pattern/useCenterDecor";
import { useSessionRingDecor } from "../../../src/desktop/ui/features/session-ring/useSessionRingDecor";
import { mergeIslandDecor } from "../../../src/desktop/ui/features/plugin-kernel/islandDecor";
import type { CollapsedSlots } from "../../../src/desktop/ui/windows/island/types";
import type { AgentActivity } from "../../../src/desktop/ui/features/center-pattern";
import type { AgentSessionEntry } from "@fuyu/plugin-services";
import { ringConfig } from "../../../src/desktop/ui/features/session-ring/ringConfig";
import { useQQNotifications } from "../../../src/desktop/ui/features/messages/qq-notifications/QQNotifications";
import { useWeChatReminders } from "../../../src/desktop/ui/features/messages/wechat/WeChatReminders";
import { useMail } from "../../../src/desktop/ui/features/messages/mail/MailPanel";
import { useFixtureLines } from "../shared/islandLines";

Object.assign(globalThis, { isTauri: true, IS_REACT_ACT_ENVIRONMENT: true });
const automated = new URLSearchParams(location.search).has("test");
const keys = ["fuyu-qq-notifications-enabled", "fuyu-wechat-reminders-enabled", "fuyu-qq-mail-settings"];
const originals = keys.map((key) => localStorage.getItem(key));
keys.forEach((key) => localStorage.removeItem(key));
window.addEventListener("beforeunload", () => {
  keys.forEach((key, index) => originals[index] === null ? localStorage.removeItem(key) : localStorage.setItem(key, originals[index]!));
});

const NOW = Date.now();
const session = (sessionId: string, phase: string, light: string, title: string, minutesAgo = 0, unseen = false): AgentSessionEntry => ({
  key: `claudeCode:${sessionId}`, provider: "claudeCode", sessionId, cwd: "F:\\code\\fuyu", title, phase, light,
  updatedAt: NOW - minutesAgo * 60_000, remoteHost: null, listed: true, unseen,
});
const BUSY = [
  session("a1", "waiting", "needs", "修复登录", 0, true),
  session("b2", "completed", "yourTurn", "写测试", 0, true),
  session("c3", "running", "working", "重构"),
  session("d4", "running", "working", "文档"),
  session("e5", "completed", "done", "已看过", 2),
  session("f6", "completed", "done", "很久以前", 60),
];
const QUIET: AgentSessionEntry[] = [];
const CROWD = [...BUSY, ...["g7", "h8", "i9", "j10", "k11", "l12"].map((id, index) => (index % 3 ? session(id, "running", "working", id) : session(id, "stale", "stale", id)))];
let pluginOn = true;
let pluginSettings: Record<string, unknown> = { style: "grid" };
let sessions: AgentSessionEntry[] = BUSY;
mockIPC((command) => {
  if (command === "get_qq_mail_state") return [{
    revision: 0, email: "", configured: false, enabled: false, syncing: false,
    status: "disabled", unreadCount: 0, items: [], lastSyncedAt: null, error: null,
  }];
  if (command === "list_plugins") return {
    allowThirdParty: false, nodeAvailable: false, powershellAvailable: true, pluginsDir: "", autoUpdate: false, trustedPublishers: [],
    plugins: [],
  };
}, { shouldMockEvents: true });

let openedPage: string | null = null;
const OPEN_AGENTS = () => { openedPage = "agents"; };
const NO_AGENTS: AgentActivity[] = [];

let corners: CSSProperties = {};

function Island({ agents, count, list, ring, report, look }: { agents: boolean; count: number; list: AgentSessionEntry[]; ring: boolean; report: (slots: CollapsedSlots) => void; look: CSSProperties }) {
  const ringDecor = useSessionRingDecor({ paused: true, sessions: list, config: ringConfig(pluginSettings), agentsOn: agents, onOpenAgents: OPEN_AGENTS });
  const slots: CollapsedSlots = mergeIslandDecor([useCenterDecor({ paused: true, agents: NO_AGENTS, markLight: false }), ring ? ringDecor : {}, useCollapsedGauges(true)]);
  report(slots);
  const qq = useQQNotifications(true);
  const wechat = useWeChatReminders(true);
  const qqMail = useMail(true);
  const preview = useLatestMessagePreview(qq, wechat, qqMail, NO_PLUGIN_NOTIFICATIONS);
  useFixtureLines({ messages: { qq: qq, wechat: wechat, mail: qqMail, plugin: NO_PLUGIN_NOTIFICATIONS, preview: preview }, agents: agents ? count : null, status: { state: "idle", label: "AI Agent 空闲或已完成" }, todoTitle: "剩余3个待办" });
  return <div className="stage" style={{ "--collapsed-island-width": "300px", ...look } as CSSProperties}>
    <IslandShell
      mode="collapsed" page="todo" isTucked={false} isDetached={true} showTitle={false}
      showCollapsedText={true} appearanceMode="classic" nativeGlassState="disabled"
      features={{ todo: true, music: false, clipboard: true, shelf: true, qq: false, wechat: false, qqMail: false, agents, translation: false, calendar: false, screenshots: false, timer: false }}
      collapsedSlots={slots}
      onOpenPage={(page) => { openedPage = page; }}
      onPageChange={() => {}} onWindowDragStart={() => {}} onCollapse={() => {}}
      onResetPosition={() => {}} minimizesToTray onMinimize={() => {}} onOpenSettings={() => {}} onOpenTranslator={() => {}} onTuck={() => {}} onReveal={() => {}} pageDigitModifiers="Alt" hoverSwitchPage={false} hoverSwitchDelayMs={0}>
      <span>待办清单</span>
    </IslandShell>
  </div>;
}

const fixtures = document.getElementById("fixtures")!;
const results = document.getElementById("results")!;
const messages: string[] = [];
function check(condition: unknown, label: string) {
  if (!condition) throw new Error(label);
  messages.push(`PASS ${label}`);
}

let live: { root: Root; box: HTMLElement } | null = null;

function isSettled(box: HTMLElement) {
  const island = box.querySelector<HTMLElement>(".island");
  if (!island || island.classList.contains("island--preparing")) return false;
  if (!island.style.getPropertyValue("--island-hover-lift")) return false;
  return box.querySelector<HTMLElement>(".island__page-pill")?.dataset.shown === "true";
}

async function waitSettled(box: HTMLElement, timeoutMs = 5000) {
  const deadline = Date.now() + timeoutMs;
  while (!isSettled(box)) {
    if (Date.now() >= deadline) throw new Error("session-ring fixture did not settle");
    await act(async () => { await new Promise((resolve) => setTimeout(resolve, 50)); });
  }
}

async function freezeLive() {
  if (!live) return;
  const { root, box } = live;
  await waitSettled(box);
  const html = box.innerHTML;
  await act(async () => root.unmount());
  box.innerHTML = html;
  live = null;
}

async function mount(caption: string, agents: boolean, count = 2) {
  await freezeLive();
  let slots: CollapsedSlots = {};
  const box = document.createElement("div");
  box.className = "fixture";
  const label = document.createElement("div");
  label.className = "caption";
  label.textContent = caption;
  fixtures.append(box, label);
  const root = createRoot(box);
  live = { root, box };
  await act(async () => {
    root.render(<StrictMode><Island agents={agents} count={count} list={sessions} ring={pluginOn} report={(next) => { slots = next; }} look={corners} /></StrictMode>);
  });
  await waitSettled(box);
  return [box.querySelector<HTMLElement>(".island__collapsed")!, slots] as const;
}

async function runChecks() {
  try {
    let [bar, slots] = await mount("AI Agent 开启：像素格替换蓝色数字", true);
    let ring = bar.querySelector<HTMLButtonElement>("button.session-ring");
    check(ring && !bar.querySelector(".island-agent-count") && bar.lastElementChild?.contains(ring!) && !slots.sideWidth,
      "AI Agent 开启时会话格替换蓝色数字，排在最右，不加宽收起条");
    const cells = [...ring!.querySelectorAll<HTMLElement>(".session-grid--3 .session-grid__cell")];
    check(cells.length === 9 && cells.map((cell) => cell.dataset.state ?? "").join(",") === "needs,yourturn,working,working,done,done,,,",
      "像素格：Agent 页列出的 6 个会话用 3×3 格，按等你确认、等你回复、运行、完成的顺序点亮（一小时前完成的照样算）");
    const box = ring!.querySelector(".session-grid")!.getBoundingClientRect();
    check(box.width === 22 && box.height === 22 && getComputedStyle(cells[0]).backgroundColor === "rgb(255, 69, 58)",
      "3×3 格 22px 见方，格子用状态色");
    check(ring!.getAttribute("aria-label") === "等你确认 1 · 等你回复 1 · 运行 2 · 完成 2，点击打开 Agent 页" && !ring!.querySelector("[title]"),
      "环用 aria-label 说明各状态数和点击去向，不用原生 title");
    openedPage = null;
    await act(async () => ring!.click());
    check(openedPage === "agents", "点击会话环打开 Agent 页");

    pluginSettings = {};
    [bar] = await mount("没选样式：默认像素格", true);
    check(bar.querySelectorAll("button.session-ring .session-grid__cell").length === 9 && !bar.querySelector(".mini-ring__label"),
      "没选样式时是像素格");
    pluginSettings = { style: "ring" };
    [bar] = await mount("样式选分段环：中心写总数", true);
    ring = bar.querySelector<HTMLButtonElement>("button.session-ring");
    check(ring!.querySelector(".mini-ring__label")?.textContent === "6" && ring!.querySelectorAll(".mini-ring__arc").length === 4,
      "分段环：中心写总数，四种状态各一段");
    check(getComputedStyle(ring!.querySelector(".mini-ring__label")!).fontSize === "12px", "分段环中心数字 12px");
    pluginSettings = { style: "bar" };
    [bar] = await mount("样式选状态条：总数加分段条", true);
    const parts = [...bar.querySelectorAll<HTMLElement>(".session-bar__part")];
    check(bar.querySelector(".session-bar__count")?.textContent === "6" && parts.map((part) => part.dataset.state).join(",") === "needs,yourturn,working,done"
      && parts[2].getBoundingClientRect().width > parts[0].getBoundingClientRect().width,
      "状态条：写总数，每种状态一段，按会话数分长短");
    pluginSettings = { style: "ring", showCount: false };
    [bar] = await mount("关掉「显示会话数」：分段环中心不写数字", true);
    check(!bar.querySelector(".mini-ring__label") && bar.querySelectorAll(".mini-ring__arc").length === 4
      && bar.querySelector(".mini-ring")!.getBoundingClientRect().width === 24, "关掉「显示会话数」：分段环只画四段、不写数字，大小不变");
    pluginSettings = { style: "bar", showCount: false };
    [bar] = await mount("关掉「显示会话数」：状态条前面不写数字", true);
    check(!bar.querySelector(".session-bar__count") && bar.querySelectorAll(".session-bar__part").length === 4, "关掉「显示会话数」：状态条只剩分段条");
    pluginSettings = { style: "signal" };
    corners = { "--island-corner-radius-size": 16, "--island-corner-shape": "squircle" } as CSSProperties;
    [bar] = await mount("样式选信号格：每种颜色一根柱子，每个会话一格（岛屿圆角 16、方圆）", true);
    const columns = [...bar.querySelectorAll<HTMLElement>(".session-signal__column")];
    const bars = (index: number) => [...columns[index].querySelectorAll<HTMLElement>(".session-signal__bar")];
    const box16 = bars(0)[0].getBoundingClientRect();
    check(columns.map((column) => `${column.dataset.column}${column.querySelectorAll("[data-state]").length}`).join(",") === "done2,working2,yourturn1,needs1",
      "信号格：从左到右完成、运行、等你回复、等你确认，每个会话亮一格");
    check(box16.height === 3 && box16.width === 6 && getComputedStyle(bars(3)[0]).backgroundColor === "rgb(255, 69, 58)"
      && columns.every((column) => column.children.length === 5 && column.getBoundingClientRect().height === 19)
      && box16.bottom === columns[0].getBoundingClientRect().bottom && !bars(3)[1].dataset.state,
    "横条 6×3px、状态色，每根柱子 5 格一样高，从下往上亮，没亮的是暗格");
    const radius16 = parseFloat(getComputedStyle(bars(0)[0]).borderTopLeftRadius);
    const shape16 = getComputedStyle(bars(0)[0]).getPropertyValue("corner-shape");
    corners = { "--island-corner-radius-size": 40, "--island-corner-shape": "round" } as CSSProperties;
    [bar] = await mount("信号格：岛屿圆角 40、圆角样式「圆角」", true);
    const round = bar.querySelector<HTMLElement>(".session-signal__bar")!;
    check(Math.abs(radius16 - (16 * 22 / 30) * 3 / 38) < 0.01 && getComputedStyle(round).borderTopLeftRadius === "1.5px"
      && getComputedStyle(round).getPropertyValue("corner-shape") !== shape16,
    "横条圆角跟外观的岛屿圆角等比缩放（最大半个条高），圆角样式（方圆 / 圆角）跟着变");
    corners = {};
    sessions = CROWD;
    [bar] = await mount("信号格：12 个会话，绿柱超过 5 格时横条变 2px", true);
    const green = [...bar.querySelectorAll<HTMLElement>(".session-signal__column[data-column='working'] .session-signal__bar")];
    check(green.length === 7 && green[0].getBoundingClientRect().height === 2 && green[6].dataset.state === "stale"
      && bar.querySelectorAll(".session-signal__column[data-column='done'] .session-signal__bar").length === 7,
    "一根柱子超过 5 格时每根柱子都加到最多 7 格、横条变 2px，可能已停的画在上面");

    pluginSettings = { style: "grid" };
    [bar] = await mount("12 个会话：最后一格是加号", true);
    const crowd = [...bar.querySelectorAll<HTMLElement>(".session-grid__cell")];
    check(crowd.length === 9 && crowd[8].dataset.state === "more" && crowd[0].dataset.state === "needs", "超过 9 个会话：亮最急的 8 个，最后一格是加号");
    sessions = BUSY.slice(0, 3);
    [bar] = await mount("三个会话：2×2 格", true);
    check(bar.querySelectorAll(".session-grid--2 .session-grid__cell").length === 4 && bar.querySelectorAll(".session-grid__cell[data-state]").length === 3,
      "四个以内用 2×2 格，没用到的格子留作暗点");
    sessions = BUSY;

    [bar, slots] = await mount("AI Agent 关闭：没有会话环", false);
    check(!bar.querySelector(".session-ring") && !slots.agentCount, "AI Agent 关闭时不显示会话环");

    sessions = QUIET;
    [bar] = await mount("没有要显示的会话：退回蓝色数字", true);
    check(bar.querySelector(".island-agent-count")?.textContent === "2" && !bar.querySelector(".session-ring"),
      "没有要显示的会话时不显示环，退回蓝色会话数");
    [bar] = await mount("蓝色数字也为 0：什么都不放", true, 0);
    check(!bar.querySelector(".session-ring, .island-agent-count"), "两边都没有会话时会话槽位为空");

    pluginOn = false;
    sessions = BUSY;
    [bar] = await mount("插件停用：照旧显示蓝色数字", true);
    check(bar.querySelector(".island-agent-count")?.textContent === "2" && !bar.querySelector(".session-ring"), "插件停用（runner 被注册表拿掉、不交装饰）时照旧显示蓝色会话数");
    await freezeLive();

    results.textContent = `${messages.join("\n")}\n\n全部 ${messages.length} 项检查通过。`;
    results.dataset.result = "passed";
  } catch (error) {
    results.textContent = `${messages.join("\n")}\nFAIL ${String(error)}`;
    results.dataset.result = "failed";
    console.error(error);
  }
}

if (automated) await runChecks();
else {
  Object.assign(globalThis, { IS_REACT_ACT_ENVIRONMENT: false });
  const sets: [string, AgentSessionEntry[]][] = [["1", BUSY.slice(2, 3)], ["3", BUSY.slice(0, 3)], ["6", BUSY], ["12", CROWD]];
  for (const [style, name] of [["grid", "像素格"], ["ring", "分段环"], ["bar", "状态条"], ["signal", "信号格"]]) {
    pluginSettings = { style };
    for (const [count, list] of sets) {
      sessions = list;
      await mount(`${name}：${count} 个会话`, true);
    }
  }
  sessions = BUSY;
  for (const [radius, shape] of [[16, "squircle"], [40, "squircle"], [16, "round"]] as const) {
    corners = { "--island-corner-radius-size": radius, "--island-corner-shape": shape } as CSSProperties;
    await mount(`信号格：岛屿圆角 ${radius}，${shape === "round" ? "圆角" : "方圆"}`, true);
  }
  corners = {};
  for (const [style, name] of [["ring", "分段环"], ["bar", "状态条"]]) {
    pluginSettings = { style, showCount: false };
    await mount(`${name}：关掉「显示会话数」`, true);
  }
  await freezeLive();
  results.textContent = "演示：收起条上的 Agent 会话环。加 ?test=1 运行检查。";
}
