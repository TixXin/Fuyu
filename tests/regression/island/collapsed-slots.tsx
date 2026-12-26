import { act, StrictMode, useState, type CSSProperties } from "react";
import { mirrorDiffers } from "./mirrorCheck";
import { checkLightDrag } from "./lightDragChecks";
import { createRoot } from "react-dom/client";
import { mockIPC } from "@tauri-apps/api/mocks";
import "../../../src/desktop/ui/styles/tokens.css";
import "../../../src/desktop/ui/windows/island/IslandApp";
import { IslandShell } from "../../../src/desktop/ui/windows/island/IslandShell";
import { useLatestMessagePreview } from "../../../src/desktop/ui/features/messages/island/useLatestMessagePreview";
import type { PluginNotificationsController } from "../../../src/desktop/ui/features/messages/island/usePluginNotifications";

const NO_PLUGIN_NOTIFICATIONS: PluginNotificationsController = { notification: null, dismiss: () => {}, runAction: () => {}, post: () => {} };
import type { CollapsedCenterConflict, CollapsedTextAlign } from "../../../src/desktop/ui/lib/settings/types";
import type { CollapsedSlots } from "../../../src/desktop/ui/windows/island/types";
import { MiniRing } from "../../../src/desktop/ui/components/MiniRing";
import { useQQNotifications } from "../../../src/desktop/ui/features/messages/qq-notifications/QQNotifications";
import { useWeChatReminders } from "../../../src/desktop/ui/features/messages/wechat/WeChatReminders";
import { useMail } from "../../../src/desktop/ui/features/messages/mail/MailPanel";
import type { KaraokeLine } from "../../../src/desktop/ui/features/media/lyrics/useCurrentLyric";
import { karaokeWords } from "../../../src/desktop/ui/features/media/lyrics/lrc";
import { karaokeLook } from "../../../src/desktop/ui/features/media/lyrics/lyricsSettings";
import { normalizeSettings } from "../../../src/desktop/ui/lib/settings/settings";
import { saveCollapsedText } from "../../../src/desktop/ui/lib/settings/collapsedText";
import { useFixtureLines } from "../shared/islandLines";

Object.assign(globalThis, { isTauri: true, IS_REACT_ACT_ENVIRONMENT: true });
const automated = new URLSearchParams(location.search).has("test");
const keys = ["fuyu-qq-notifications-enabled", "fuyu-wechat-reminders-enabled", "fuyu-qq-mail-settings"];
const originals = keys.map((key) => localStorage.getItem(key));
keys.forEach((key) => localStorage.removeItem(key));
window.addEventListener("beforeunload", () => {
  keys.forEach((key, index) => originals[index] === null ? localStorage.removeItem(key) : localStorage.setItem(key, originals[index]!));
});
mockIPC((command) => {
  if (command === "get_qq_mail_state") return [{
    revision: 0, email: "", configured: false, enabled: false, syncing: false,
    status: "disabled", unreadCount: 0, items: [], lastSyncedAt: null, error: null,
  }];
}, { shouldMockEvents: true });

type State = {
  slots?: CollapsedSlots;
  task: string | null;
  todoCount?: number | null;
  agents: boolean;
  count: number;
  agentTitle?: string;
  lyric?: string;
  karaoke?: KaraokeLine;
  centerConflict?: CollapsedCenterConflict;
  textAlign?: CollapsedTextAlign;
  showQuietButton?: boolean;
};
const usageRing = <MiniRing rings={[{ value: 0.62, color: "#7ccfff" }, { value: 0.28, color: "#b9a6ff" }]} ariaLabel="5 小时 62%，7 天 28%" title="5 小时 62%，7 天 28%" />;
const sessionRing = <MiniRing segments={[{ value: 0.5, color: "#5ad19a" }, { value: 0.25, color: "#f5c46b" }, { value: 0.25, color: "#ff8a80" }]} size={22} label="4" ariaLabel="4 个会话" title="4 个会话：2 运行，1 等待，1 出错" />;
const DEMO: State = {
  slots: { center: <span style={{ color: "var(--text-2)", fontSize: 13 }}>· · ·</span>, gauges: [{ id: "usage:claudeCode", node: usageRing }], agentCount: sessionRing },
  task: null, agents: true, count: 4,
};
let change: (next: Partial<State>) => void;
let openedPage: string | null = null;
let [drags, opens] = [0, 0];

function Fixture() {
  const [state, setState] = useState<State>(automated ? { task: "剩余3个待办", agents: false, count: 0 } : DEMO);
  change = (next) => setState((current) => ({ ...current, ...next }));
  const qq = useQQNotifications(true);
  const wechat = useWeChatReminders(true);
  const qqMail = useMail(true);
  const preview = useLatestMessagePreview(qq, wechat, qqMail, NO_PLUGIN_NOTIFICATIONS);
  useFixtureLines({ messages: { qq: qq, wechat: wechat, mail: qqMail, plugin: NO_PLUGIN_NOTIFICATIONS, preview: preview }, agents: state.agents ? state.count : null, status: { state: "idle", label: "AI Agent 空闲或已完成" }, todoTitle: state.task, todoCount: state.todoCount ?? null, agentSession: state.agentTitle ? { provider: "codex", label: "Codex", title: state.agentTitle } : null, lyricLine: state.lyric ? { text: state.lyric, index: 3, longest: state.lyric, ...(state.karaoke && { karaoke: state.karaoke }) } : null });
  return <div className="stage" style={{ "--collapsed-island-width": "300px" } as CSSProperties}>
    <IslandShell
      mode="collapsed" page="todo" isTucked={false} isDetached={true} showTitle={false}
      showCollapsedText={true} appearanceMode="classic" nativeGlassState="disabled"
      features={{ todo: true, music: false, clipboard: true, shelf: true, qq: false, wechat: false, qqMail: false, agents: state.agents, translation: false, calendar: false, screenshots: false, timer: false }}
      collapsedSlots={state.slots}
      centerConflict={state.centerConflict}
      textAlign={state.textAlign}
      showQuietButton={state.showQuietButton}
      onOpenPage={(page) => { openedPage = page; opens += 1; }}
      onPageChange={() => {}} onWindowDragStart={() => { drags += 1; }} onCollapse={() => {}}
      onResetPosition={() => {}} minimizesToTray onMinimize={() => {}} onOpenSettings={() => {}} onOpenTranslator={() => {}} onTuck={() => {}} onReveal={() => {}} pageDigitModifiers="Alt" hoverSwitchPage={false} hoverSwitchDelayMs={0}>
      <span>待办清单</span>
    </IslandShell>
  </div>;
}

const messages: string[] = [];
function check(condition: unknown, label: string) {
  if (!condition) throw new Error(label);
  messages.push(`PASS ${label}`);
}
const bar = () => document.querySelector<HTMLElement>(".island__collapsed")!;
const set = (next: Partial<State>) => act(async () => {
  change(next);
});
const lightDrag = (selector: string, name: string) => checkLightDrag({ check, bar, seen: () => ({ drags, opens }) }, selector, name);
async function frameUntil(ready: () => boolean) {
  const deadline = performance.now() + 1500;
  while (!ready() && performance.now() < deadline) await act(async () => { await new Promise(requestAnimationFrame); });
}
async function settle() {
  const deadline = performance.now() + 1500;
  while (bar().querySelector(".island__summary-layer--outgoing, .island__summary-layer--incoming")) {
    if (performance.now() > deadline) throw new Error("等待摘要动画结束超时");
    await act(async () => { await new Promise(requestAnimationFrame); });
  }
}
const results = document.getElementById("results")!;
const rings = document.getElementById("rings")!;

async function runChecks() {
  try {
    const plain = bar().innerHTML;
    for (const slots of [{}, { center: null, gauges: [], agentCount: undefined }] as CollapsedSlots[]) {
      await set({ slots });
      check(bar().innerHTML === plain, `空槽位不改变收起条（${JSON.stringify(slots)}）`);
    }
    await set({ slots: undefined, task: null });
    await settle();
    const empty = bar().innerHTML;
    for (const slots of [{}, { center: null, gauges: [], agentCount: undefined }] as CollapsedSlots[]) {
      await set({ slots });
      check(bar().innerHTML === empty && !bar().querySelector(".island__center-slot, .island__gauge-slot, .island__open-button--center"),
        `摘要为空时空槽位不渲染外层元素（${JSON.stringify(slots)}）`);
    }
    await set({ slots: undefined, task: "剩余3个待办" });
    await settle();
    await set({ slots: undefined, agents: true, count: 2 });
    const withCount = bar().innerHTML;
    await set({ slots: {} });
    check(bar().innerHTML === withCount, "AI Agent 开启时空槽位仍显示原会话数");

    await set({ agents: false, count: 0, slots: { center: <span className="test-center">中</span> } });
    check(!bar().querySelector(".island__center-slot"), "有待办摘要时不显示中心槽位");
    await set({ task: null, todoCount: 5 });
    await settle();
    const count = bar().querySelector<HTMLElement>(".island__todo-count")!;
    const [patternBox, countBox] = [count.querySelector(".test-center")!.getBoundingClientRect(), count.getBoundingClientRect()];
    check(count.textContent?.includes("5") && !bar().querySelector(".island__center-slot") && patternBox.left - countBox.left < 1 && patternBox.right <= countBox.right,
      "只有剩余待办数时，中心图案排在待办数前面");
    await set({ slots: {} });
    check(!bar().querySelector(".island__todo-center"), "中心图案关着时待办数前面没有空位");
    await set({ todoCount: null, slots: { center: <span className="test-center">中</span> } });
    await set({ task: null, agents: true, count: 2, slots: { center: <span className="test-center">中</span>, gauges: [{ id: "usage:claudeCode", node: <span className="test-gauge" style={{ display: "block", width: 42, height: 20 }} /> }] } });
    const box = (selector: string) => bar().querySelector(selector)!.getBoundingClientRect();
    const mirrored = await mirrorDiffers();
    check(mirrored === null, `带中心图案和仪表环的收起条，镜像和真岛逐个元素对得上（${mirrored}）`);
    const [pattern, slot, light, gauges] = [box(".test-center"), box(".island__center-slot"), box(".island__pulse"), box(".island__gauge-slot")];
    const shell = bar().getBoundingClientRect();
    check(light.right - shell.left !== shell.right - gauges.left
      && Math.abs(pattern.left + pattern.width / 2 - (shell.left + shell.width / 2)) < 1
      && Math.abs(pattern.top + pattern.height / 2 - (shell.top + 19)) < 1, "摘要为空时中心图案对准岛的中线，不随左右两侧的宽度偏移");
    check(slot.left >= light.right && slot.right <= gauges.left, "中心槽位在状态灯与右侧元素之间，不压住仪表");
    const centerSlot = () => bar().querySelector<HTMLElement>(".island__center-slot")!;
    check(!centerSlot().hasAttribute("data-crowded") && getComputedStyle(centerSlot()).visibility === "visible", "两侧有空位时中心图案照常显示");
    const wide = (width: number) => set({ task: null, agents: true, count: 2, slots: { center: <span className="test-center">中</span>, gauges: [{ id: "usage:claudeCode", node: <span className="test-gauge" style={{ display: "block", width, height: 20 }} /> }] } });
    const crowdedNow = () => centerSlot().hasAttribute("data-crowded") && getComputedStyle(centerSlot()).visibility === "hidden";
    await wide(400);
    await frameUntil(crowdedNow);
    const [crowdedSlot, wideGauge] = [box(".island__center-slot"), box(".island__gauge-slot")];
    check(wideGauge.left < crowdedSlot.right && crowdedNow(),
      `一侧放满、碰到中线时中心图案让开，不盖在功能项上（仪表左缘 ${Math.round(wideGauge.left)}，图案右缘 ${Math.round(crowdedSlot.right)}）`);
    await wide(42);
    await frameUntil(() => !crowdedNow());
    check(!centerSlot().hasAttribute("data-crowded") && getComputedStyle(centerSlot()).visibility === "visible", "两侧让出空位后中心图案重新显示");
    openedPage = null;
    await act(async () => bar().querySelector<HTMLElement>(".test-center")!.click());
    check(openedPage === "todo", "点中心图案和点小岛一样打开页面");
    await set({ agents: false, count: 0 });

    await set({ slots: { gauges: [{ id: "usage:claudeCode", node: <span className="test-gauge" /> }] } });
    const gauge = () => bar().querySelector(".island__gauge-slot")!;
    const flow = () => [...bar().children].flatMap((child) => child.classList.contains("island__bar-unit") ? [...child.children] : [child]);
    const lastTwo = () => flow().slice(-2);
    check(lastTwo()[0] === gauge() && lastTwo()[1]?.classList.contains("island__quiet-button"),
      "仪表槽位在收起灰点之前");
    await set({ agents: true, count: 2 });
    check(lastTwo()[0] === gauge() && lastTwo()[1]?.classList.contains("island-agent-count"),
      "仪表槽位在会话数之前");
    const arrange = (items: unknown[] | null) => act(async () => {
      if (items) localStorage.setItem("fuyu-collapsed-items", JSON.stringify({ version: 1, items }));
      else localStorage.removeItem("fuyu-collapsed-items");
      window.dispatchEvent(new StorageEvent("storage", { key: "fuyu-collapsed-items" }));
    });
    const lightBox = bar().querySelector(".island__pulse")!.getBoundingClientRect();
    const textLeft = bar().querySelector(".island__open-button")!.getBoundingClientRect().left;
    await arrange([{ id: "status-light", zone: "left" }, { id: "session-count", zone: "left" }, { id: "usage:claudeCode", zone: "right", hidden: true }]);
    check(flow()[0]?.classList.contains("island__pulse") && flow()[1]?.classList.contains("island-agent-count")
      && !bar().querySelector(".island__gauge-slot") && lastTwo()[1]?.classList.contains("island-agent-count") === false,
      "按用户的排列：会话数放到左侧状态灯后面，隐藏的仪表不显示（C12）");
    await arrange([{ id: "status-light", zone: "left", hidden: true }]);
    check(!bar().querySelector(".island__pulse") && gauge(), "状态灯也能隐藏");
    await arrange(null);
    check(flow()[0]?.classList.contains("island__pulse") && lastTwo()[0] === gauge()
      && Math.abs(bar().querySelector(".island__pulse")!.getBoundingClientRect().left - lightBox.left) < 0.5
      && Math.abs(bar().querySelector(".island__open-button")!.getBoundingClientRect().left - textLeft) < 0.5,
      "没有排列时和原来的布局一样");
    openedPage = null;
    await act(async () => bar().querySelector<HTMLElement>(".island__pulse")!.click());
    check(openedPage === "todo", "点状态灯和点小岛一样打开页面");
    await lightDrag(".island__pulse", "状态灯圆点");
    const island = bar().closest(".island--collapsed")!;
    check(getComputedStyle(island).backgroundImage === "none", "纯色模式下收起的岛只有底色，没有明暗渐变（D14）");
    await set({ slots: { statusLight: <span className="test-mark-light" style={{ display: "block", width: 54, height: 25 }} /> } });
    check(flow()[0]?.classList.contains("island__mark-light") && bar().querySelector(".test-mark-light") && !bar().querySelector(".island__pulse"),
      "状态灯槽位代替圆点，位置不变");
    openedPage = null;
    await act(async () => bar().querySelector<HTMLElement>(".island__mark-light")!.click());
    check(openedPage === "todo", "点悬岛状态灯和点小岛一样打开页面");
    await lightDrag(".island__mark-light", "水母");
    await set({ slots: { agentCount: <span className="test-sessions" /> } });
    check(bar().querySelector(".test-sessions") && !bar().querySelector(".island-agent-count"), "AI Agent 开启时会话槽位替换蓝色数字");
    await set({ agents: false });
    check(!bar().querySelector(".test-sessions") && bar().querySelector(".island__quiet-button"), "AI Agent 关闭时会话槽位不显示，保留收起灰点");

    await set({ agentTitle: "修复登录", slots: { center: <span className="test-center" />, agentIcon: <span className="test-agent-icon" /> } });
    const session = bar().querySelector(".island__agent-session")!;
    check(session.querySelector(".test-agent-icon") && !session.querySelector(".agent-provider-icon") && !bar().querySelector(".test-center"),
      "有 Agent 标题时图标槽位替换标题前的 Agent 图标，中心槽隐藏");
    await set({ slots: {} });
    check(bar().querySelector(".island__agent-session .agent-provider-icon"), "图标槽位为空时照旧显示 Agent 图标");
    await set({ agentTitle: undefined });

    await set({ task: "剩余3个待办", lyric: "故事的小黄花" });
    check(bar().querySelector(".island__lyric")?.textContent === "故事的小黄花" && !bar().querySelector(".island__active-task"), "有歌词时显示当前这句，代替待办");
    openedPage = null;
    await act(async () => bar().querySelector<HTMLElement>(".island__open-button")!.click());
    check(openedPage === "todo", "点歌词也打开首页，不进音乐页");
    await act(async () => saveCollapsedText({ order: ["todos", "meeting", "lyrics", "agent"] }));
    check(bar().querySelector(".island__active-task")?.textContent?.includes("剩余3个待办") && !bar().querySelector(".island__lyric"), "文字的先后把待办排到歌词前面，收起条改显示待办");
    await act(async () => saveCollapsedText({ hidden: ["todos"] }));
    check(bar().querySelector(".island__lyric")?.textContent === "故事的小黄花" && !bar().querySelector(".island__active-task"), "把待办隐藏后，收起条回到歌词");
    await act(async () => saveCollapsedText({ order: null, hidden: [] }));
    await set({ agentTitle: "修复登录" });
    check(!bar().querySelector(".island__lyric") && bar().querySelector(".island__agent-session-title")?.textContent === "修复登录", "外部传来 Agent 标题时不显示歌词");
    await set({ agentTitle: undefined });

    const karaokeSettings = normalizeSettings({ lyricsKaraokeColor: "custom", lyricsKaraokeCustomColor: "#ff0000", lyricsKaraokeFollow: false });
    const words = karaokeWords({ timeMs: 0, text: "故事的小黄花" }, 4_000, true)!;
    await set({ lyric: "故事的小黄花", karaoke: { words, positionMs: 1_000, sampledAt: Date.now(), clock: "a", look: karaokeLook(karaokeSettings) } });
    const lit = [...bar().querySelectorAll<HTMLElement>(".island__lyric .karaoke__word")];
    check(lit.map((word) => word.textContent).join("") === "故事的小黄花" && bar().querySelector(".island__lyric .island__agent-session-title")?.getAttribute("aria-label") === "故事的小黄花",
      "逐字高亮：每个字一段，读屏仍读整句");
    check(parseFloat(getComputedStyle(lit[0]).animationDelay) < 0 && parseFloat(getComputedStyle(lit[5]).animationDelay) > 0, "已经唱过的字立刻亮，后面的字按时间等着");
    check(getComputedStyle(bar().querySelector<HTMLElement>(".island__lyric .karaoke")!).getPropertyValue("--karaoke-lit").trim() === "#ff0000", "高亮颜色按设置");
    const longLine = "一句特别特别长的歌词长到收起的岛放不下需要往左移动才能看到正在唱的字";
    const followLook = karaokeLook(normalizeSettings({}));
    await set({ lyric: longLine, karaoke: { words: karaokeWords({ timeMs: 0, text: longLine }, 9_000, true)!, positionMs: 0, sampledAt: Date.now(), clock: "b", look: followLook } });
    await act(async () => { await new Promise(requestAnimationFrame); });
    check(bar().querySelector(".island__lyric .karaoke__track--moving"), "放不下的长句会跟着往左移");
    await set({ agentTitle: undefined, lyric: undefined, karaoke: undefined, task: null });

    await arrange([{ id: "status-light", zone: "left" }, { id: "bar-clock", zone: "center" }]);
    await set({ task: null, agents: false, count: 0, showQuietButton: false, slots: {} });
    const clockSlot = bar().querySelector<HTMLElement>(".island__center-slot .clock-chip");
    check(clockSlot !== null && !bar().querySelector(".island__quiet-button"),
      "内置时钟放在中间车道时在中心槽位居中渲染，且可隐藏右侧快速收起圆点（C253）");
    const digitNodes = [...(clockSlot?.querySelectorAll<HTMLElement>(".clock-chip__digit") ?? [])];
    const prevFont = clockSlot?.style.fontFamily ?? "";
    if (clockSlot) clockSlot.style.fontFamily = '"Fusion Pixel", "Microsoft YaHei", sans-serif';
    const [firstDigit, secondDigit] = digitNodes;
    const savedTexts = [firstDigit?.textContent ?? "", secondDigit?.textContent ?? ""];
    if (firstDigit && secondDigit) {
      firstDigit.textContent = "1";
      secondDigit.textContent = "8";
    }
    const narrowWidth = firstDigit?.getBoundingClientRect().width ?? 0;
    const wideWidth = secondDigit?.getBoundingClientRect().width ?? 0;
    if (firstDigit && secondDigit) {
      firstDigit.textContent = savedTexts[0];
      secondDigit.textContent = savedTexts[1];
    }
    if (clockSlot) clockSlot.style.fontFamily = prevFont;
    check(digitNodes.length >= 4 && narrowWidth > 0 && Math.abs(narrowWidth - wideWidth) < 0.01,
      `时钟每个数字占固定 1ch 槽位，比例字体下 1 与 8 同宽不抖动（${narrowWidth.toFixed(2)} vs ${wideWidth.toFixed(2)}，D208）`);
    await set({ task: "写接口文档", centerConflict: "left", textAlign: "center" });
    check(!bar().querySelector(".island__center-slot")
      && flow().some((node) => node.classList.contains("clock-chip"))
      && bar().querySelector(".island__open-button")?.getAttribute("data-align") === "center",
      "有待办摘要且选退到左侧时，居中时钟让位到左侧，摘要文字居中对齐（C253）");
    await set({ task: "写接口文档", centerConflict: "right" });
    const rightFlow = flow();
    check(!bar().querySelector(".island__center-slot") && rightFlow[rightFlow.length - 1]?.classList.contains("clock-chip"),
      "有待办摘要且选退到右侧时，居中时钟让位到右侧（C253）");
    await set({ task: null, centerConflict: "hide", textAlign: "left", showQuietButton: true });
    await arrange(null);

    await act(async () => createRoot(rings).render(<>
      <MiniRing rings={[{ value: 0.5, color: "red" }, { value: 0, color: "blue" }]} ariaLabel="两圈" title="两圈提示" />
      <MiniRing segments={[{ value: 0.3, color: "red" }, { value: 0.2, color: "green" }, { value: 0, color: "blue" }]} label="7" size={24} ariaLabel="分段" />
      <MiniRing rings={[{ value: 1, color: "red" }]} ariaLabel="满圈" />
    </>));
    const [concentric, segmented, full] = [...rings.querySelectorAll<HTMLElement>(".mini-ring")];
    check(concentric.getAttribute("role") === "img" && concentric.getAttribute("aria-label") === "两圈" && concentric.title === "两圈提示", "MiniRing 用调用方的 aria-label 和提示");
    check(concentric.querySelectorAll(".mini-ring__track").length === 2 && concentric.querySelectorAll(".mini-ring__arc").length === 1, "同心双环：两条底轨，值为 0 的环不画弧");
    check(concentric.querySelector("svg")!.getAttribute("width") === "20", "默认尺寸 20px");
    check(segmented.querySelectorAll(".mini-ring__track").length === 1 && segmented.querySelectorAll(".mini-ring__arc").length === 2, "分段环：一条底轨，两段非零弧");
    check(segmented.querySelector(".mini-ring__label")?.textContent === "7" && segmented.getBoundingClientRect().width === 24, "分段环中心标签与自定义尺寸");
    const fullArc = full.querySelector(".mini-ring__arc")!;
    check(fullArc.getAttribute("stroke-dasharray")?.endsWith(" 0") && getComputedStyle(fullArc).strokeLinecap === "round", "满值画整圈，圆头");

    results.textContent = `${messages.join("\n")}\n\n全部 ${messages.length} 项检查通过。`;
    results.dataset.result = "passed";
  } catch (error) {
    results.textContent = `${messages.join("\n")}\nFAIL ${String(error)}`;
    results.dataset.result = "failed";
    console.error(error);
  }
}

await act(async () => { createRoot(document.getElementById("fixture")!).render(<StrictMode><Fixture /></StrictMode>); });
if (automated) await runChecks();
else {
  Object.assign(globalThis, { IS_REACT_ACT_ENVIRONMENT: false });
  createRoot(rings).render(<>{usageRing}{sessionRing}<MiniRing rings={[{ value: 0.9, color: "#ff8a80" }, { value: 0.4, color: "#b9a6ff" }]} size={28} strokeWidth={3} ariaLabel="28px" /></>);
  results.textContent = "演示：中心槽位、同心双环（仪表槽位）、分段会话环（替换会话数）。加 ?test=1 运行检查。";
}
