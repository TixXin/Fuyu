import { act, StrictMode, useState, type CSSProperties } from "react";
import { createRoot } from "react-dom/client";
import { mockIPC } from "@tauri-apps/api/mocks";
import "../../../src/desktop/ui/styles/tokens.css";
import "../../../src/desktop/ui/windows/island/IslandApp";
import { IslandShell } from "../../../src/desktop/ui/windows/island/IslandShell";
import { applyIslandNotch, notchExpandedExtra, notchFittedWidth, notchPanelWidth } from "../../../src/desktop/ui/windows/island/notch";
import { islandFormLayout, PILL_TOP_GAP } from "../../../src/desktop/ui/windows/island/islandForm";
import { defaultNotchRingSettings, notchRingLook } from "../../../src/desktop/ui/lib/settings/notchRingSettings";
import type { NotchRingView } from "../../../src/desktop/ui/windows/island/notch-ring/NotchRing";
import type { IslandForm, TuckStyle } from "../../../src/desktop/ui/lib/settings/types";
import type { IslandNotch } from "../../../src/desktop/ui/windows/island/api";
import type { PluginNotificationsController } from "../../../src/desktop/ui/features/messages/island/usePluginNotifications";
import { useQQNotifications } from "../../../src/desktop/ui/features/messages/qq-notifications/QQNotifications";
import { useWeChatReminders } from "../../../src/desktop/ui/features/messages/wechat/WeChatReminders";
import { useMail } from "../../../src/desktop/ui/features/messages/mail/MailPanel";
import { useFixtureLines } from "../shared/islandLines";

Object.assign(globalThis, { isTauri: true, IS_REACT_ACT_ENVIRONMENT: true });
const automated = new URLSearchParams(location.search).has("test");
const NO_PLUGIN_NOTIFICATIONS: PluginNotificationsController = { notification: null, dismiss: () => {}, runAction: () => {}, post: () => {} };
const SIMULATED: IslandNotch = { width: 72, height: 32, simulated: true };
const REAL: IslandNotch = { width: 200, height: 32 };
const MAC_RING = defaultNotchRingSettings(true);
const RING: NotchRingView = {
  island: { ...notchRingLook(MAC_RING, "Island"), style: "hairline" },
  panel: notchRingLook(MAC_RING, "Panel"),
  accent: "#74d6ff",
  paused: false,
};
mockIPC((command) => {
  if (command === "list_plugin_views") return { views: [], status: [] };
  if (command === "get_qq_mail_state") return [];
}, { shouldMockEvents: true });

type State = { form: IslandForm; notch: IslandNotch | null; tucked: boolean; expanded: boolean; popup: boolean; light: boolean; lip: number; tuckStyle: TuckStyle; lipHeight: number; dpr: number };
let change: (next: Partial<State>) => void;

function Fixture() {
  const [state, setState] = useState<State>({ form: "top", notch: null, tucked: false, expanded: false, popup: false, light: false, lip: 0, tuckStyle: "edge", lipHeight: 0, dpr: 1 });
  change = (next) => setState((current) => ({ ...current, ...next }));
  const qq = useQQNotifications(true);
  const wechat = useWeChatReminders(true);
  const qqMail = useMail(true);
  const width = notchFittedWidth(300, state.notch, 1);
  useFixtureLines({ messages: { qq: qq, wechat: wechat, mail: qqMail, plugin: NO_PLUGIN_NOTIFICATIONS, preview: null }, agents: 0, status: { state: "idle", label: "AI Agent 空闲或已完成" }, barText: !state.notch, todoTitle: "写周报和整理会议记录" });
  return <div className={state.light ? "stage island-light" : "stage"} style={{ "--collapsed-island-width": `${width}px`, "--island-scale": 1, "--island-collapsed-scale": 1, "--island-expanded-scale": 1, ...(state.dpr !== 1 ? { "--island-device-pixel": `${1 / state.dpr}px` } : {}), "--expanded-island-width": `${state.popup ? notchPanelWidth(400, state.notch, 1, true) : notchPanelWidth(560, state.notch, 1, false)}px`, "--expanded-island-height": "306px" } as CSSProperties}>
    <IslandShell
      mode={state.expanded ? "expanded" : "collapsed"} page={state.popup ? "agents" : "todo"} popup={state.popup} isTucked={state.tucked} tuckStyle={state.tuckStyle} tuckLipHeight={state.lipHeight} tuckLipWidth={state.lip} isDetached={islandFormLayout({ islandForm: state.form, marginY: 0, menuBarPlacement: "notch" }).marginY > 0} showTitle={false}
      showCollapsedText={!state.notch} appearanceMode="classic" nativeGlassState="disabled" notchRing={RING}
      features={{ todo: true, music: true, clipboard: true, shelf: true, qq: true, wechat: true, qqMail: true, agents: true, translation: true, calendar: true, screenshots: true } as never}
      onOpenPage={() => {}}
      onPageChange={() => {}} onWindowDragStart={() => {}} onCollapse={() => {}}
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
const island = () => document.querySelector<HTMLElement>(".island")!;
const bar = () => document.querySelector<HTMLElement>(".island__collapsed")!;
const surface = () => document.querySelector<HTMLElement>(".island__surface")!;
const box = (element: Element) => element.getBoundingClientRect();
const radius = (corner: "borderTopLeftRadius" | "borderBottomLeftRadius") => parseFloat(getComputedStyle(island())[corner]);
const set = (next: Partial<State>) => act(async () => {
  if (next.notch !== undefined) applyIslandNotch(next.notch);
  if (next.form) document.documentElement.dataset.islandForm = next.form;
  change(next);
});
async function settleTransitions() {
  await act(async () => { await new Promise((resolve) => setTimeout(resolve, 900)); });
}
const results = document.getElementById("results")!;

function assertClippedContainer(container: HTMLElement, anchor: HTMLElement, label: string) {
  const before = anchor.getBoundingClientRect().top - container.getBoundingClientRect().top;
  const savedX = window.scrollX;
  const savedY = window.scrollY;
  const probe = document.createElement("button");
  probe.type = "button";
  probe.textContent = "probe";
  Object.assign(probe.style, { position: "absolute", top: `${container.clientHeight + 240}px`, left: `${container.clientWidth + 120}px`, width: "24px", height: "24px" });
  container.appendChild(probe);
  try {
    probe.focus();
    probe.scrollIntoView({ block: "end", inline: "end" });
    const afterImplicit = anchor.getBoundingClientRect().top - container.getBoundingClientRect().top;
    const implicitTop = container.scrollTop;
    const implicitLeft = container.scrollLeft;
    container.scrollTop = 120;
    container.scrollLeft = 60;
    const afterDirect = anchor.getBoundingClientRect().top - container.getBoundingClientRect().top;
    check(
      implicitTop === 0 && implicitLeft === 0 && container.scrollTop === 0 && container.scrollLeft === 0
        && Math.abs(afterImplicit - before) < 0.5 && Math.abs(afterDirect - before) < 0.5,
      `${label}（隐式 scrollTop=${implicitTop}，直接 scrollTop=${container.scrollTop}，偏移=${(afterImplicit - before).toFixed(1)}）`,
    );
  } finally {
    probe.remove();
    container.scrollTop = 0;
    container.scrollLeft = 0;
    window.scrollTo(savedX, savedY);
  }
}

function assertInnerListScrollable(host: HTMLElement, container: HTMLElement, label: string) {
  const list = document.createElement("div");
  const inner = document.createElement("div");
  Object.assign(list.style, { height: "60px", overflowY: "auto" });
  inner.style.height = "240px";
  list.appendChild(inner);
  host.appendChild(list);
  try {
    list.scrollTop = 80;
    check(list.scrollTop > 0 && container.scrollTop === 0, label);
  } finally {
    list.remove();
  }
}

async function runChecks() {
  try {
    const layout = (islandForm: IslandForm, marginY = 0, menuBarPlacement: "notch" | "below" = "notch") => islandFormLayout({ islandForm, marginY, menuBarPlacement });
    check(layout("top").marginY === 0 && !layout("top").fitNotch && !layout("top").underMenuBar && layout("top", 0, "below").underMenuBar, "贴顶：离顶照「顶部距离」，菜单栏照设置");
    check(layout("pill").marginY === PILL_TOP_GAP && layout("pill", 30).marginY === 30 && layout("pill").underMenuBar && !layout("pill").fitNotch, "药丸：离顶至少 10，Mac 上从菜单栏下沿算");
    check(layout("auto", 20, "below").marginY === 20 && layout("auto", 20, "below").underMenuBar && !layout("auto").fitNotch && layout("auto").autoForm && !layout("top").autoForm, "自动：先按贴顶排，由 Rust 按所在屏换成刘海");
    check(layout("notch", 40, "below").marginY === 0 && layout("notch", 40, "below").fitNotch && !layout("notch", 0, "below").underMenuBar, "刘海：贴住顶边、压在菜单栏上");

    await set({ form: "top" });
    await settleTransitions();
    check(Math.abs(box(island()).height - 38) < 1 && radius("borderTopLeftRadius") === 0, "贴顶：高 38，上角是直的（贴住顶边）");
    check(getComputedStyle(surface()).boxShadow === "none", "贴顶没有投影");

    await set({ form: "pill" });
    await settleTransitions();
    check(radius("borderTopLeftRadius") > 0 && Math.abs(radius("borderTopLeftRadius") - radius("borderBottomLeftRadius")) < 0.5, "药丸：四个角一样圆");
    check(getComputedStyle(surface()).boxShadow.includes("0.35"), "药丸：深色岛下面有 35% 的投影");
    await set({ light: true });
    await settleTransitions();
    check(getComputedStyle(surface()).boxShadow.includes("0.18"), "药丸：浅色岛的投影淡一些（18%）");
    await set({ light: false, tucked: true });
    await settleTransitions();
    check(getComputedStyle(surface()).boxShadow === "none", "药丸收起到顶边时不画投影");
    await set({ tucked: false, expanded: true });
    await settleTransitions();
    check(getComputedStyle(surface()).boxShadow.includes("0.35") && radius("borderTopLeftRadius") > 0, "药丸展开后仍是悬空的圆角面板，带投影");
    assertClippedContainer(surface(), document.querySelector<HTMLElement>(".island__header")!, "药丸展开态：焦点/scrollIntoView 不会让 .island__surface 滚出画面");
    assertInnerListScrollable(document.querySelector<HTMLElement>(".island__content")!, surface(), "药丸展开态：内部可滚动列表仍能正常滚动，岛面自身保持 0 滚动");
    await set({ expanded: false });

    await set({ form: "notch", notch: SIMULATED });
    await settleTransitions();
    check(document.documentElement.dataset.islandNotch === "simulated", "没有真刘海时画模拟刘海");
    check(notchFittedWidth(280, SIMULATED, 1) === 240 && notchFittedWidth(300, SIMULATED, 1) === 240, "模拟刘海宽 240");
    check(Math.abs(box(island()).width - 240) < 1 && Math.abs(box(island()).height - 32) < 1, "模拟刘海 240×32");
    check(getComputedStyle(island()).backgroundColor === "rgb(0, 0, 0)" && Math.abs(radius("borderBottomLeftRadius") - 14) < 0.5, "模拟刘海纯黑，下角 14");
    const gap = bar().querySelector<HTMLElement>(".island__notch-gap");
    check(gap && Math.abs(box(gap).width - 72) < 1 && Math.abs(box(gap).left + box(gap).width / 2 - (box(island()).left + box(island()).width / 2)) < 1, "中间空出约 30%（72px），正好在正中");
    check(bar().querySelector(".island__notch-wing--left .island__pulse"), "Agent 灯在左翼");
    check(bar().scrollWidth <= bar().clientWidth + 1, "两翼的内容不撑出刘海");
    check(!document.querySelector(".notch-ring"), "模拟刘海收起时不画摄像头刘海内圈");
    check(notchExpandedExtra(SIMULATED, 1, true) === 0 && notchPanelWidth(560, SIMULATED, 1, false) === 560, "模拟刘海展开时不加高、不加宽");
    await set({ light: true });
    await settleTransitions();
    check(getComputedStyle(island()).backgroundColor === "rgb(0, 0, 0)", "浅色岛折叠成刘海时也是纯黑");
    await set({ expanded: true });
    await settleTransitions();
    const header = document.querySelector<HTMLElement>(".island__header")!;
    check(getComputedStyle(header).display !== "grid" || !getComputedStyle(header).gridTemplateColumns.includes("88px"), "模拟刘海展开后标签栏不让出中间");
    check(!document.querySelector(".notch-ring"), "模拟刘海展开面板（如 MacBook 合盖外接无刘海屏）不画摄像头刘海内圈");
    check(!getComputedStyle(island()).backgroundImage.includes("linear-gradient"), "浅色岛展开后跟主题，顶部不变黑");
    await set({ light: false });
    await settleTransitions();
    check(getComputedStyle(island()).backgroundImage.includes("linear-gradient"), "深色岛展开后顶部从纯黑过渡");
    await set({ popup: true });
    await settleTransitions();
    const band = document.querySelector<HTMLElement>(".island__notch-band");
    check(!band || getComputedStyle(band).display === "none", "模拟刘海弹出卡片时不画真刘海那条标题带");
    await set({ popup: false, expanded: false, tucked: true });
    await settleTransitions();
    check(Math.abs(box(island()).width - 240) < 1 && Math.abs(box(island()).height - 32) < 1, "模拟刘海贴边收起时同宽（窗口上滑露 6px，由原生端移动）");

    await set({ notch: REAL, tucked: false, expanded: true });
    await settleTransitions();
    check(Boolean(document.querySelector(".notch-ring")), "真刘海展开面板照常画摄像头刘海内圈");
    await set({ expanded: false, tucked: true });
    await settleTransitions();
    check(document.documentElement.dataset.islandNotch === "on" && Math.abs(box(island()).width - (REAL.width - 4)) < 1, "真刘海收起照旧缩进刘海里");

    await set({ lip: 120 });
    await settleTransitions();
    check(Math.abs(box(island()).width - (REAL.width - 4)) < 1, "调窄露出宽度不影响刘海收起");
    await set({ form: "top", notch: null });
    await settleTransitions();
    check(Math.abs(box(island()).width - 120) < 1, "贴顶收起时露出的那一条缩到设置的 120 宽");
    const tuckedStyle = getComputedStyle(island());
    const tuckedBottomLeft = radius("borderBottomLeftRadius");
    const tuckedBottomRight = parseFloat(tuckedStyle.borderBottomRightRadius);
    check(island().classList.contains("island--tuck-edge") && Math.abs(tuckedBottomLeft - 10) < 0.2 && Math.abs(tuckedBottomRight - 10) < 0.2, "标准露边（10px）底部两角收敛到可见高度内，保持圆角不切平");
    check(/^inset\((?:28px|max\(0px, 100% - 10px\)) -120px 0px\)$/.test(tuckedStyle.clipPath), `标准露边只裁屏外顶部，底部保持 0 不切圆角（实测 ${tuckedStyle.clipPath}）`);
    check(tuckedStyle.filter.includes("blur(0.4px)"), "贴边露边启用边缘柔化减轻非整数缩放锯齿");

    await set({ tuckStyle: "line" });
    await settleTransitions();
    const lineStyle = getComputedStyle(island());
    check(Math.abs(radius("borderBottomLeftRadius") - 4) < 0.2 && /^inset\((?:34px|max\(0px, 100% - 4px\)) -120px 0px\)$/.test(lineStyle.clipPath), `极简细线（4px）底部圆角同步收敛到 4px（实测 ${lineStyle.clipPath}）`);

    document.documentElement.dataset.islandTopTuckClipped = "true";
    try {
      await set({ tuckStyle: "edge", lipHeight: 0, dpr: 1 });
      await settleTransitions();
      const clippedEdge = getComputedStyle(island());
      check(Math.abs(box(island()).height - 10) < 0.5 && clippedEdge.clipPath === "none" && radius("borderTopLeftRadius") === 0 && Math.abs(radius("borderBottomLeftRadius") - 10) < 0.2, `上下双屏原地裁剪露边：高 10px、顶角直、底角圆、无屏外裁切（实测 h=${box(island()).height.toFixed(1)}, clip=${clippedEdge.clipPath}）`);
      await set({ tuckStyle: "line" });
      await settleTransitions();
      check(Math.abs(box(island()).height - 4) < 0.5, `上下双屏原地裁剪细线：高 4px（实测 h=${box(island()).height.toFixed(1)}）`);
    } finally {
      delete document.documentElement.dataset.islandTopTuckClipped;
    }

    document.documentElement.dataset.islandEdge = "bottom";
    document.documentElement.dataset.islandBottomTuckClipped = "true";
    try {
      await set({ tuckStyle: "edge", lipHeight: 0, dpr: 1 });
      await settleTransitions();
      const clippedBottomEdge = getComputedStyle(island());
      check(Math.abs(box(island()).height - 10) < 0.5 && clippedBottomEdge.clipPath === "none" && Math.abs(radius("borderTopLeftRadius") - 10) < 0.2 && radius("borderBottomLeftRadius") === 0, `上下双屏底边原地裁剪露边：高 10px、顶角圆、底角直、无屏外裁切（实测 h=${box(island()).height.toFixed(1)}, clip=${clippedBottomEdge.clipPath}）`);
      await set({ tuckStyle: "line" });
      await settleTransitions();
      check(Math.abs(box(island()).height - 4) < 0.5, `上下双屏底边原地裁剪细线：高 4px（实测 h=${box(island()).height.toFixed(1)}）`);
    } finally {
      delete document.documentElement.dataset.islandBottomTuckClipped;
      document.documentElement.dataset.islandEdge = "top";
    }

    await set({ tuckStyle: "edge", lipHeight: 7, dpr: 1.5 });
    await settleTransitions();
    const scaledRadius = radius("borderBottomLeftRadius");
    check(scaledRadius <= 7 && Math.abs(scaledRadius - 20 / 3) < 0.2, `150% 缩放下自定义 7px 露边圆角向下对齐设备像素（实测 ${scaledRadius.toFixed(2)}px）`);

    await set({ tuckStyle: "hidden", lipHeight: 0, dpr: 1 });
    await settleTransitions();
    check(!island().classList.contains("island--tuck-edge"), "贴边隐身不挂露边样式");

    await set({ tucked: false, tuckStyle: "edge" });
    await settleTransitions();
    const revealedStyle = getComputedStyle(island());
    check(box(island()).width > 200, "露出来后恢复整座岛的宽度");
    check(!island().classList.contains("island--tuck-edge") && radius("borderBottomLeftRadius") > 15 && revealedStyle.filter === "none" && revealedStyle.clipPath === "none", "露出后恢复原折叠圆角并去掉滤镜与裁剪，不模糊文字");
    await set({ tucked: true, lip: 400 });
    await settleTransitions();
    check(box(island()).width > 200 && box(island()).width < 400, "露出宽度比岛宽时按岛宽");
    await set({ lip: 0 });

    await set({ form: "top", notch: null, tucked: false });
    await settleTransitions();
    check(!bar().querySelector(".island__notch-gap") && Math.abs(box(island()).height - 38) < 1, "切回贴顶后收起条照旧");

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
  results.textContent = "演示：贴顶 / 药丸 / 刘海三种形态。加 ?test=1 运行检查。";
}
