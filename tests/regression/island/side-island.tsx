import { act, StrictMode, useState, useSyncExternalStore, type CSSProperties, type ReactNode } from "react";
import { createRoot } from "react-dom/client";
import { mockIPC } from "@tauri-apps/api/mocks";
import { emit } from "@tauri-apps/api/event";
import "../../../src/desktop/ui/styles/tokens.css";
import "../../../src/desktop/ui/windows/island/IslandApp";
import { ensureIslandBuiltins } from "../../../src/desktop/ui/windows/island/slots/builtins";
import "../../../src/desktop/ui/windows/island/topEdge";
import { IslandShell } from "../../../src/desktop/ui/windows/island/IslandShell";
import type { PluginNotificationsController } from "../../../src/desktop/ui/features/messages/island/usePluginNotifications";
import { useQQNotifications } from "../../../src/desktop/ui/features/messages/qq-notifications/QQNotifications";
import { useWeChatReminders } from "../../../src/desktop/ui/features/messages/wechat/WeChatReminders";
import { useMail } from "../../../src/desktop/ui/features/messages/mail/MailPanel";
import type { MediaState } from "../../../src/desktop/ui/features/media/api";
import type { MessagePreview } from "../../../src/desktop/ui/features/messages/messagePreview";
import type { LevelChange } from "../../../src/desktop/ui/features/system-levels/api";
import { useFixtureLines } from "../shared/islandLines";
import { updatePluginNames } from "../../../src/desktop/ui/features/plugin-kernel/pluginNames";
import "../../../src/desktop/ui/features/timer/TimerChip.css";
import { windowSlots } from "../../../src/desktop/ui/features/plugin-kernel/slots";

const FULL_DEVICES = { camera: ["会议"], microphone: [] };
const NO_DEVICES = { camera: [], microphone: [] };

Object.assign(globalThis, { isTauri: true, IS_REACT_ACT_ENVIRONMENT: true });
const automated = new URLSearchParams(location.search).has("test");
const NO_PLUGIN_NOTIFICATIONS: PluginNotificationsController = { notification: null, dismiss: () => {}, runAction: () => {}, post: () => {} };
const MEDIA: MediaState = {
  available: false, audioActive: false, audioPeak: 0, playbackStatus: "unavailable",
  title: null, artist: null, album: null, thumbnail: null, positionMs: 0, durationMs: 0,
  canSeek: false, canNext: false, canPrevious: false, shuffleActive: null, canShuffle: false,
  repeatMode: "unknown", canRepeat: false, volume: -1, sourceApp: null, activeSessionId: null,
  sessions: [], updatedAt: 0,
};
const PLAYING: MediaState = { ...MEDIA, available: true, playbackStatus: "playing", title: "晴天", thumbnail: "data:image/gif;base64,R0lGODlhAQABAIAAAP///wAAACH5BAEAAAAALAAAAAABAAEAAAICRAEAOw==" };
const LYRIC = { text: "故事的小黄花 从出生那年就飘着", index: 0, longest: "故事的小黄花 从出生那年就飘着" };
const PREVIEW: MessagePreview = { source: "qq", title: "张三", body: "下午三点的会改到四点了，记得带上周报", receivedAt: 1 };
const reported: number[] = [];
const bubbleRects: unknown[] = [];
mockIPC((command, payload) => {
  if (command === "list_plugin_views") return { views: [], status: [] };
  if (command === "get_qq_mail_state") return [];
  if (command === "set_island_side_column") reported.push((payload as { height: number }).height);
  if (command === "set_island_side_bubble_rect") bubbleRects.push((payload as { rect: unknown }).rect);
}, { shouldMockEvents: true });

type State = {
  side: "left" | "right";
  expanded: boolean;
  tucked: boolean;
  full: boolean;
  gauges: number;
  chip: string | null;
  cover: boolean;
  preview: MessagePreview | null;
  level: LevelChange | null;
  height: number | null;
  lyric: boolean;
};
let change: (next: Partial<State>) => void;

const PLUGIN = "@someone/clocks";
let clockShown = false;
const clockListeners = new Set<() => void>();
const setClockShown = (next: boolean) => act(async () => { clockShown = next; for (const listener of clockListeners) listener(); });
function ClockBar() {
  const shown = useSyncExternalStore((listener) => { clockListeners.add(listener); return () => clockListeners.delete(listener); }, () => clockShown);
  return shown ? <span className="clock-bar">东京 14:05</span> : null;
}
const opened: string[] = [];
const actions: string[] = [];
const registry = windowSlots("island");
registry.add("island.page/v1", { id: "clocks", component: () => null }, PLUGIN, { external: true });
registry.add("island.collapsed/v1", { id: "clocks-bar", opens: "clocks", component: ClockBar }, PLUGIN, { external: true });
registry.add("island.collapsed/v1", { id: "idle-bar", component: () => null }, "@someone/idle", { external: true });

function Fixture() {
  const [state, setState] = useState<State>({ side: "left", expanded: false, tucked: false, full: false, gauges: 0, chip: null, cover: false, preview: null, level: null, height: null, lyric: false });
  change = (next) => setState((current) => ({ ...current, ...next }));
  const qq = useQQNotifications(true);
  const wechat = useWeChatReminders(true);
  const qqMail = useMail(true);
  const gauges: { id: string; node: ReactNode }[] = Array.from({ length: state.gauges }, (_, index) => ({ id: `gauge-${index}`, node: <span className="gauge-dot">{index}</span> }));
  if (state.chip) gauges.push({ id: "timer", node: <button type="button" className="timer-chip timer-chip--done"><svg width={11} height={11} /><span className="timer-chip__time">{state.chip}</span></button> });
  useFixtureLines({ messages: { qq: qq, wechat: wechat, mail: qqMail, plugin: NO_PLUGIN_NOTIFICATIONS, preview: state.preview }, agents: state.full ? 3 : 0, status: { state: state.full ? "running" : "idle", label: "AI Agent" }, todoCount: state.full ? 5 : null, levelPopup: state.level, deviceUse: state.full ? FULL_DEVICES : NO_DEVICES, media: state.full ? PLAYING : MEDIA, sideCover: state.cover, lyricLine: state.lyric ? LYRIC : null, sideLyric: state.lyric, shelfCount: state.full ? 2 : null });
  return <div className="stage" style={{ "--collapsed-island-width": "340px", "--island-scale": 1, "--island-collapsed-scale": 1, "--island-expanded-scale": 1, "--expanded-island-width": "560px", "--expanded-island-height": "306px", "--island-top-fillet-size": 8 } as CSSProperties}>
    <IslandShell
      mode={state.expanded ? "expanded" : "collapsed"} page="todo" isTucked={state.tucked} isDetached side={state.side} sideHeight={state.height} showTitle={false}
      showCollapsedText appearanceMode="classic" nativeGlassState="disabled"
      collapsedSlots={{ gauges }}
      features={{ todo: true, music: true, clipboard: true, shelf: true, qq: true, wechat: true, qqMail: true, agents: true, translation: true, calendar: true, screenshots: true } as never}
      onOpenPage={(page) => opened.push(page)}
      onPageChange={(page) => actions.push(`page:${page}`)} onWindowDragStart={() => {}} onCollapse={() => actions.push("collapse")}
      onResetPosition={() => {}} minimizesToTray onMinimize={() => {}} onOpenSettings={() => actions.push("settings")} onOpenTranslator={() => actions.push("translator")} onTuck={() => {}} onReveal={() => actions.push("reveal")} pageDigitModifiers="Alt" hoverSwitchPage={false} hoverSwitchDelayMs={0}>
      <span>待办清单</span>
    </IslandShell>
  </div>;
}

const messages: string[] = [];
function check(condition: unknown, label: string) {
  if (!condition) throw new Error(label);
  messages.push(`PASS ${label}`);
}
const island = () => document.querySelector<HTMLElement>(".island")!;
const stageBox = () => document.querySelector<HTMLElement>(".stage")!.getBoundingClientRect();
const box = (selector: string) => document.querySelector(selector)!.getBoundingClientRect();
const near = (a: number, b: number) => Math.abs(a - b) < 1;
const items = () => [...document.querySelectorAll<HTMLElement>("[data-side-item]")].map((row) => row.dataset.sideItem);
const set = (next: Partial<State>) => act(async () => { change(next); });
async function settleTransitions() {
  await act(async () => { await new Promise((resolve) => setTimeout(resolve, 900)); });
}
const last = <T,>(list: T[]) => list[list.length - 1];
async function waitFor(ready: () => boolean, label: string) {
  for (let tries = 0; tries < 60 && !ready(); tries += 1) await act(async () => { await new Promise((resolve) => setTimeout(resolve, 50)); });
  if (!ready()) throw new Error(`等不到：${label}`);
}
const hasPluginRow = () => items().includes("plugin-bar:clocks-bar");
const results = document.getElementById("results")!;

async function runChecks() {
  try {
    await settleTransitions();
    let shell = island().getBoundingClientRect();
    check(near(shell.left, stageBox().left) && near(shell.top, stageBox().top), "左侧竖向岛贴着舞台左上");
    check(near(shell.width, 44) && near(shell.height, 48), "只有 Agent 时是 44×48 的竖向岛");
    check(last(reported) === 48, "把竖向岛高度报给原生");
    const style = getComputedStyle(island());
    check(parseFloat(style.borderTopLeftRadius) === 0 && parseFloat(style.borderBottomLeftRadius) === 0, "贴边一侧是直边");
    check(parseFloat(style.borderTopRightRadius) > 0 && parseFloat(style.borderBottomRightRadius) > 0, "朝屏幕内一侧是圆角");
    const fillet = getComputedStyle(island(), "::before");
    check(fillet.opacity === "1" && near(parseFloat(fillet.top), -8) && near(parseFloat(fillet.left), 0), "贴边角做反向圆弧（上方）");
    const rim = getComputedStyle(island(), "::after");
    check(near(parseFloat(rim.top), -8) && near(parseFloat(rim.bottom), -8) && rim.clipPath.startsWith("shape(evenodd") && !rim.clipPath.includes(" ccw"), "描边是一圈，连着上下两个反向圆弧");
    check(getComputedStyle(document.querySelector(".island__side-handle")!).opacity === "0", "没收起时不显示把手");

    await set({ full: true });
    await setClockShown(true);
    await waitFor(hasPluginRow, "插件那行出现");
    await settleTransitions();
    shell = island().getBoundingClientRect();
    check(items().join(",") === "agent,music,todo,device-camera,shelf,plugin-bar:clocks-bar", "图标从上到下按收起条的顺序排，插件的收起项排在最后");
    check(!items().includes("plugin-bar:idle-bar"), "插件收起项没内容时不占一行");
    await act(async () => { updatePluginNames([{ id: PLUGIN, icon: "missing.png" }]); });
    const pluginCell = '[data-side-item="plugin-bar:clocks-bar"]';
    await waitFor(() => Boolean(document.querySelector(`${pluginCell} svg`)) && !document.querySelector(`${pluginCell} img`), "插件图标读不到时换成通用图标，不留破图");
    check(true, "插件图标读不到时换成通用图标，不留破图");
    document.querySelector<HTMLElement>('[data-side-item="plugin-bar:clocks-bar"] button')!.click();
    check(last(opened) === "clocks", "点插件那行打开它登记的页面");
    for (const [sideItem, expectedPage] of [["agent", "agents"], ["music", "music"], ["todo", "todo"], ["shelf", "shelf"]] as const) {
      await act(async () => {
        const button = document.querySelector<HTMLElement>(`[data-side-item="${sideItem}"] button`);
        if (!button) throw new Error(`Missing side item button: ${sideItem}`);
        button.click();
      });
      check(last(opened) === expectedPage, `点侧边竖向岛 ${sideItem} 图标打开 ${expectedPage} 页`);
    }
    await setClockShown(false);
    await waitFor(() => !hasPluginRow(), "插件那行收回");
    check(!hasPluginRow(), "插件收起项变空后那行收回");
    await setClockShown(true);
    await waitFor(hasPluginRow, "插件那行回来");
    await settleTransitions();
    check(hasPluginRow(), "插件收起项又有内容时那行回来");
    check(near(shell.height, 218) && last(reported) === 218, "高度随内容长到 218");
    check(document.querySelector(".island-side-ring")!.textContent === "3", "Agent 环里写会话数");
    check(document.querySelector('[data-side-item="todo"] .island-side-cell__num')!.textContent === "5", "待办写数字");

    await set({ cover: true });
    check(document.querySelector('[data-side-item="music"] img'), "开了「音乐显示封面」时音乐那行是封面");
    await set({ cover: false, gauges: 8 });
    await settleTransitions();
    const more = document.querySelector<HTMLElement>(".island-side-more");
    check(more && /^\+\d+$/.test(more.textContent ?? ""), "放不下时最后一行是 +N");
    check(island().getBoundingClientRect().height <= 300, "竖向岛不超过 300 高");
    await set({ gauges: 0 });
    for (const chip of ["00:00", "59:59", "1:00:00"]) {
      await set({ chip });
      const row = box('[data-side-item="timer"]');
      const inner = box('[data-side-item="timer"] .timer-chip');
      const time = box('[data-side-item="timer"] .timer-chip__time');
      check(inner.left >= row.left && inner.right <= row.right && time.left >= inner.left && time.right <= inner.right && inner.height <= row.height, `计时 ${chip} 竖着放进 44 宽的侧边岛，不超出`);
    }
    await set({ chip: null });

    await set({ height: 320 });
    await settleTransitions();
    shell = island().getBoundingClientRect();
    check(near(shell.height, 320) && last(reported) === 320, "定了高度时竖向岛就是这么高");
    check(box('[data-side-item="agent"]').top - shell.top > 20, "没有歌词时图标在竖向岛中间");
    await set({ lyric: true });
    await settleTransitions();
    shell = island().getBoundingClientRect();
    const lyric = document.querySelector(".media-side-lyric");
    check(lyric && getComputedStyle(lyric).writingMode === "vertical-rl", "侧边歌词竖排");
    check(box('[data-side-item="music"]').height > 100, "多出的高度给了音乐那行");
    check(near(box('[data-side-item="plugin-bar:clocks-bar"]').bottom, shell.bottom - 10), "音乐后面的图标排到底部");
    await set({ height: null, lyric: false });
    await settleTransitions();

    await set({ preview: PREVIEW });
    await settleTransitions();
    const bubble = box(".island-side-bubble");
    shell = island().getBoundingClientRect();
    check(near(bubble.left, shell.right), "消息气泡从岛的右边长出来");
    check(bubble.top >= shell.top && bubble.bottom <= shell.bottom, "气泡在岛的直边段内");
    check(document.querySelector(".island-side-bubble")!.textContent!.includes("记得带上周报"), "气泡里是消息内容");
    check(bubbleRects.some((rect) => rect !== null), "把气泡的点击区域报给原生");
    await set({ preview: null, level: { kind: "volume", level: 0.4, muted: false } });
    check(document.querySelector(".island-side-bubble"), "音量提示也走气泡");
    await set({ level: null });
    check(!document.querySelector(".island-side-bubble") && last(bubbleRects) === null, "提示结束气泡收回，点击区域清掉");

    await set({ tucked: true });
    await settleTransitions();
    shell = island().getBoundingClientRect();
    check(near(shell.width, 12) && near(shell.height, 72), "收起时缩成 12×72 的把手");
    check(getComputedStyle(document.querySelector(".island__side-handle")!).opacity === "1", "收起时显示把手");
    check(getComputedStyle(document.querySelector(".island-side-column")!).opacity === "0", "收起时竖向岛内容隐藏");
    actions.length = 0;
    const openedBeforeHandle = opened.length;
    await act(async () => {
      island().dispatchEvent(new MouseEvent("mouseover", { bubbles: true }));
    });
    check(actions.includes("reveal"), "收起时鼠标移入侧边岛触发唤醒");
    await act(async () => {
      document.querySelector<HTMLElement>(".island__side-handle")!.click();
    });
    check(opened.length > openedBeforeHandle, "收起时点击侧边把手触发打开页面");
    await set({ tucked: false, expanded: true });
    await settleTransitions();
    shell = island().getBoundingClientRect();
    check(near(shell.left, stageBox().left) && near(shell.width, 560) && near(shell.height, 306), "展开成横版面板，贴着左边");
    check(getComputedStyle(document.querySelector(".island-side-column")!).opacity === "0", "展开时竖向岛内容隐藏");
    actions.length = 0;
    await act(async () => {
      document.querySelector<HTMLElement>(".island__header .dot-button--music")!.click();
      document.querySelector<HTMLElement>(".island__header .island__collapse-target")!.click();
      document.querySelector<HTMLElement>(".island__header .island-settings-button")!.click();
      document.querySelector<HTMLElement>(".island__header .island-translate-button")!.click();
    });
    check(
      actions.includes("page:music") && actions.includes("collapse") && actions.includes("settings") && actions.includes("translator"),
      `侧边岛展开后页头切页、收起、设置、翻译按钮均可响应（${actions.join(",")}）`,
    );

    await set({ expanded: false, side: "right", preview: PREVIEW });
    await settleTransitions();
    shell = island().getBoundingClientRect();
    check(near(shell.right, stageBox().right), "右侧竖向岛贴着舞台右边");
    check(near(box(".island-side-bubble").right, shell.left), "右侧时气泡往左长出来");
    await set({ preview: null });

    await act(async () => { await emit("island-drag-edge-hint", { edge: "left", offset: 120 }); });
    const hint = box(".island-drag-hint--left");
    check(near(hint.left, 118.5) && hint.height > 100, "拖到侧边 16px 内时屏幕边上出现提示线");
    await act(async () => { await emit("island-drag-edge-hint", null); });
    check(!document.querySelector(".island-drag-hint"), "离开或松手时提示线消失");
    await settleTransitions();

    results.textContent = `${messages.join("\n")}\n\n全部 ${messages.length} 项检查通过。`;
    results.dataset.result = "passed";
  } catch (error) {
    results.textContent = `${messages.join("\n")}\nFAIL ${String(error)}`;
    results.dataset.result = "failed";
    console.error(error);
  }
}

await ensureIslandBuiltins();
document.documentElement.dataset.islandEdge = "left";
document.documentElement.dataset.islandTopEdge = "detached";
await act(async () => { createRoot(document.getElementById("fixture")!).render(<StrictMode><Fixture /></StrictMode>); });
if (automated) await runChecks();
else {
  Object.assign(globalThis, { IS_REACT_ACT_ENVIRONMENT: false });
  results.textContent = "演示：吸在屏幕左侧的竖向岛。加 ?test=1 运行检查。";
}
