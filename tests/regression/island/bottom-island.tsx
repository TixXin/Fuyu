import { act, StrictMode, useState, type CSSProperties } from "react";
import { createRoot } from "react-dom/client";
import { mockIPC } from "@tauri-apps/api/mocks";
import "../../../src/desktop/ui/styles/tokens.css";
import "../../../src/desktop/ui/windows/island/IslandApp";
import { applyStageAlign } from "../../../src/desktop/ui/windows/island/topEdge";
import { IslandShell } from "../../../src/desktop/ui/windows/island/IslandShell";
import { useIslandGlass } from "../../../src/desktop/ui/windows/island/useIslandGlass";
import { DEFAULT_SETTINGS } from "../../../src/desktop/ui/lib/settings/settingsDefaults";
import type { IslandSettings, TuckStyle } from "../../../src/desktop/ui/lib/settings/types";
import type { PluginNotificationsController } from "../../../src/desktop/ui/features/messages/island/usePluginNotifications";
import { useQQNotifications } from "../../../src/desktop/ui/features/messages/qq-notifications/QQNotifications";
import { useWeChatReminders } from "../../../src/desktop/ui/features/messages/wechat/WeChatReminders";
import { useMail } from "../../../src/desktop/ui/features/messages/mail/MailPanel";
import { HIDE_TOOLTIP_EVENT } from "../../../src/desktop/ui/components/IconButtonTooltip";
import { useFixtureLines } from "../shared/islandLines";
import { animationsDone, until } from "../shared/pollUntil";

Object.assign(globalThis, { isTauri: true, IS_REACT_ACT_ENVIRONMENT: true });
const automated = new URLSearchParams(location.search).has("test");
const NO_PLUGIN_NOTIFICATIONS: PluginNotificationsController = { notification: null, dismiss: () => {}, runAction: () => {}, post: () => {} };
mockIPC((command) => {
  if (command === "list_plugin_views") return { views: [], status: [] };
  if (command === "get_qq_mail_state") return [];
}, { shouldMockEvents: true });

type State = { expanded: boolean; glass: boolean; taskbarClear: boolean; tucked: boolean; tuckStyle: TuckStyle; lipHeight: number };
const GLASS_SETTINGS: IslandSettings = { ...DEFAULT_SETTINGS, appearanceMode: "liquidGlass", glassRim: true, glassSheen: true, glassBackdrop: "none" };
let change: (next: Partial<State>) => void;

function Fixture() {
  const [state, setState] = useState<State>({ expanded: false, glass: false, taskbarClear: false, tucked: false, tuckStyle: "edge", lipHeight: 0 });
  change = (next) => setState((current) => ({ ...current, ...next }));
  const mode = state.expanded ? "expanded" : "collapsed";
  const { glass, glassStyle } = useIslandGlass({ settings: GLASS_SETTINGS, background: "#101418", accent: "#ffb020", cover: null, mode, isTucked: state.tucked, quiet: false, reducedMotion: false });
  const qq = useQQNotifications(true);
  const wechat = useWeChatReminders(true);
  const qqMail = useMail(true);
  useFixtureLines({ messages: { qq: qq, wechat: wechat, mail: qqMail, plugin: NO_PLUGIN_NOTIFICATIONS, preview: null }, agents: 0, status: { state: "idle", label: "AI Agent 空闲或已完成" }, todoTitle: "写周报和整理会议记录" });
  const glassVariables = state.glass ? { "--island-background-color": "#101418", "--glass-tint-color": "#101418", "--glass-collapsed-tint-color": "#101418", "--glass-shadow-alpha": 0.2, ...glassStyle } : {};
  return <div className={`stage${state.taskbarClear ? " stage--taskbar-clear" : ""}`} style={{ "--collapsed-island-width": "340px", "--island-scale": 1, "--island-collapsed-scale": 1, "--island-expanded-scale": 1, "--expanded-island-width": "560px", "--expanded-island-height": "306px", "--island-top-fillet-size": 8, ...glassVariables } as CSSProperties}>
    <IslandShell
      mode={mode} page="todo" isTucked={state.tucked} tuckStyle={state.tuckStyle} tuckLipHeight={state.lipHeight} isDetached showTitle={false}
      showCollapsedText appearanceMode={state.glass ? "liquidGlass" : "classic"} nativeGlassState={state.glass ? "css-fallback" : "disabled"} glass={state.glass ? glass : undefined}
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
const stage = () => document.querySelector<HTMLElement>(".stage")!;
const box = (selector: string) => document.querySelector(selector)!.getBoundingClientRect();
const near = (a: number, b: number) => Math.abs(a - b) < 1;
const dockTo = (edge: "top" | "bottom") => {
  document.documentElement.dataset.islandEdge = edge;
  document.documentElement.dataset.islandTopEdge = edge === "top" ? "attached" : "detached";
};
const set = (next: Partial<State>) => act(async () => { change(next); });
const outerShadows = (value: string) => value === "none" ? [] : value.split(/,(?![^(]*\))/).filter((shadow) => !shadow.includes("inset") && !/rgba\(0, 0, 0, 0\)/.test(shadow) && /[1-9][\d.]*px/.test(shadow));
const hoverCard = () => document.querySelector<HTMLElement>(".island-hover-card");
const glassShown = () => getComputedStyle(document.querySelector(".island__glass")!).display !== "none";
const settled = (ready: () => boolean) => until(() => animationsDone(stage()) && ready());
const results = document.getElementById("results")!;

function assertClipped(container: HTMLElement, anchor: HTMLElement, label: string) {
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
    const implicitTop = container.scrollTop;
    container.scrollTop = 120;
    const after = anchor.getBoundingClientRect().top - container.getBoundingClientRect().top;
    check(
      implicitTop === 0 && container.scrollTop === 0 && Math.abs(after - before) < 0.5,
      `${label}（隐式 scrollTop=${implicitTop}，直接 scrollTop=${container.scrollTop}）`,
    );
  } finally {
    probe.remove();
    container.scrollTop = 0;
    container.scrollLeft = 0;
    window.scrollTo(savedX, savedY);
  }
}

async function runChecks() {
  try {
    dockTo("bottom");
    await settled(() => near(island().getBoundingClientRect().bottom, stage().getBoundingClientRect().bottom));
    const shell = island().getBoundingClientRect();
    check(near(shell.bottom, stage().getBoundingClientRect().bottom), "收起的岛贴在舞台底部");
    check(near(shell.height, 38), "收起的岛还是 38 高的横向胶囊");
    const style = getComputedStyle(island());
    check(parseFloat(style.borderBottomLeftRadius) === 0 && parseFloat(style.borderBottomRightRadius) === 0, "贴底一侧是直边");
    check(parseFloat(style.borderTopLeftRadius) > 0 && parseFloat(style.borderTopRightRadius) > 0, "上方两角是圆角");
    const fillet = getComputedStyle(island(), "::before");
    check(fillet.opacity === "1" && near(parseFloat(fillet.left), -8) && near(parseFloat(fillet.right), -8) && fillet.clipPath.startsWith("shape(") && / cw[,)]/.test(fillet.clipPath) && !fillet.clipPath.includes(" ccw"), "两个下角画向下翻的反向圆弧");
    check(near(box(".island__collapsed").bottom, shell.bottom), "收起层贴着岛的下沿");

    await set({ expanded: true });
    await settled(() => near(island().getBoundingClientRect().height, 306));
    const panel = island().getBoundingClientRect();
    check(near(panel.bottom, stage().getBoundingClientRect().bottom) && near(panel.height, 306), "面板往上展开，下沿不动");
    check(near(box(".island__expanded").bottom, panel.bottom) && near(box(".island__expanded").top, panel.top), "展开层贴着岛的下沿，填满面板");
    check(box(".island__header").top >= panel.top - 0.5, "标签栏在面板顶部，不出岛");

    dockTo("top");
    await settled(() => near(island().getBoundingClientRect().top, stage().getBoundingClientRect().top));
    check(near(island().getBoundingClientRect().top, stage().getBoundingClientRect().top), "换回顶边时面板从顶部往下展开");
    await set({ expanded: false });
    await settled(() => near(island().getBoundingClientRect().height, 38));
    check(parseFloat(getComputedStyle(island()).borderTopLeftRadius) === 0 && parseFloat(getComputedStyle(island()).borderBottomLeftRadius) > 0, "顶边的造型不变：上直下圆");

    dockTo("bottom");
    await set({ glass: true });
    await settled(() => island().classList.contains("island--glass-rim"));
    check(outerShadows(getComputedStyle(island()).boxShadow).length > 0 && glassShown(), "不在任务栏上时，收起的玻璃岛照旧有外阴影和玻璃层");

    const pulse = document.querySelector<HTMLElement>(".island__pulse")!;
    pulse.setAttribute("title", "CPU 12% · 内存 50%");
    pulse.dispatchEvent(new PointerEvent("pointerover", { bubbles: true, clientX: pulse.getBoundingClientRect().left + 4 }));
    await until(() => hoverCard() !== null);
    check(outerShadows(getComputedStyle(hoverCard()!).boxShadow).length > 0, "不在任务栏上时，悬浮提示照旧有外阴影");

    document.documentElement.dataset.islandTaskbar = "placed";
    await set({ taskbarClear: true });
    await settled(() => stage().classList.contains("stage--taskbar-clear"));
    const clear = getComputedStyle(island());
    check(clear.boxShadow === "none", "任务栏上透明的岛没有阴影");
    check(clear.backgroundImage === "none" && clear.backgroundColor === "rgba(0, 0, 0, 0)", "任务栏上透明的岛没有底色和玻璃渐变");
    check(!glassShown(), "任务栏上透明的岛不画液态玻璃层");
    check(getComputedStyle(island(), "::after").display === "none" && getComputedStyle(island(), "::before").display === "none", "任务栏上透明的岛不画流光边和描边");
    check(getComputedStyle(hoverCard()!).boxShadow === "none", "任务栏上透明的岛，悬浮提示没有阴影");

    await set({ taskbarClear: false });
    await settled(() => !stage().classList.contains("stage--taskbar-clear"));
    const restingLift = island().style.getPropertyValue("--island-hover-lift");
    island().style.setProperty("--island-hover-lift", "1");
    check(outerShadows(getComputedStyle(island()).boxShadow).length === 0, "任务栏上跟随主题的岛没有外阴影，悬停抬起也没有");
    check(glassShown(), "任务栏上跟随主题的岛保留玻璃层");
    check(getComputedStyle(hoverCard()!).boxShadow === "none", "任务栏上跟随主题的岛，悬浮提示也没有阴影");
    island().style.setProperty("--island-hover-lift", restingLift || "0");

    window.dispatchEvent(new Event(HIDE_TOOLTIP_EVENT));
    delete pulse.dataset.tooltip;
    await until(() => hoverCard() === null);

    await set({ expanded: true });
    await settled(() => near(island().getBoundingClientRect().height, 306));
    check(outerShadows(getComputedStyle(island()).boxShadow).length > 0, "任务栏上点开的面板照旧有外阴影");
    assertClipped(document.querySelector<HTMLElement>(".island__surface")!, document.querySelector<HTMLElement>(".island__header")!, "任务栏上展开面板：.island__surface 不会被隐式滚动移出画面");
    assertClipped(document.querySelector<HTMLElement>(".island__glass")!, document.querySelector<HTMLElement>(".island__glass-flow")!, "任务栏上展开面板：.island__glass 不会被隐式滚动");
    assertClipped(document.querySelector<HTMLElement>(".island__glass-flow")!, document.querySelector<HTMLElement>(".island__glass-flow i")!, "任务栏上展开面板：.island__glass-flow 不会被隐式滚动");

    delete document.documentElement.dataset.islandTaskbar;
    await set({ expanded: false, glass: false, tucked: true, tuckStyle: "edge", lipHeight: 0 });
    await settled(() => island().classList.contains("island--tuck-edge") && Math.abs(parseFloat(getComputedStyle(island()).borderTopLeftRadius) - 10) < 0.2);
    const bottomTucked = getComputedStyle(island());
    check(Math.abs(parseFloat(bottomTucked.borderTopLeftRadius) - 10) < 0.2 && Math.abs(parseFloat(bottomTucked.borderTopRightRadius) - 10) < 0.2 && parseFloat(bottomTucked.borderBottomLeftRadius) === 0, "贴底标准露边时顶部两角收敛到 10px，贴底一侧保持直边");
    check(/^inset\(0px -120px (?:28px|max\(0px, 100% - 10px\))\)$/.test(bottomTucked.clipPath), `贴底露边只裁屏外底部，顶部圆角不切平（实测 ${bottomTucked.clipPath}）`);
    await set({ tucked: false });
    dockTo("top");
    await settled(() => near(island().getBoundingClientRect().height, 38) && island().classList.contains("island--appearance-classic") && !island().classList.contains("island--tuck-edge"));

    const stageRect = stage().getBoundingClientRect();
    const workRight = stageRect.width - 14;
    const workLeft = workRight - 1920;
    const anchorX = workRight - 180 - stageRect.width / 2;
    applyStageAlign({
      anchorX,
      anchorY: 0,
      workLeft,
      workTop: 0,
      workWidth: 1920,
      workHeight: 1040,
      clampX: true,
      clampY: false,
    });
    await settled(() => near(island().getBoundingClientRect().right, stageRect.left + workRight - 10));
    const rightCollapsedBefore = island().getBoundingClientRect();
    check(
      near(rightCollapsedBefore.left, stageRect.left + workRight - 350) && near(rightCollapsedBefore.right, stageRect.left + workRight - 10),
      "贴近屏幕右边的收起岛保持在原始偏移位置",
    );

    await set({ expanded: true });
    const midExpandedLayerLeft = box(".island__expanded").left;
    const midCollapsedLayerLeft = box(".island__collapsed").left;
    check(
      near(midExpandedLayerLeft, stageRect.left + workRight - 560) && near(midCollapsedLayerLeft, rightCollapsedBefore.left),
      "贴右展开动画启动瞬间两层内容均钉在各自目标列，不随外壳横移闪烁",
    );
    await settled(() => near(island().getBoundingClientRect().width, 560) && near(island().getBoundingClientRect().height, 306));
    const rightExpanded = island().getBoundingClientRect();
    check(
      near(rightExpanded.right, stageRect.left + workRight) && near(rightExpanded.left, stageRect.left + workRight - 560),
      "贴右展开后面板右沿严格收在工作区右边界内，不超出屏幕",
    );
    check(
      near(box(".island__expanded").left, rightExpanded.left) && near(box(".island__expanded").right, rightExpanded.right),
      "贴右展开后内容层与面板外壳完全对齐",
    );

    await set({ expanded: false });
    await settled(() => near(island().getBoundingClientRect().width, 340) && near(island().getBoundingClientRect().height, 38));
    const rightCollapsedAfter = island().getBoundingClientRect();
    check(
      near(rightCollapsedAfter.left, rightCollapsedBefore.left) && near(rightCollapsedAfter.right, rightCollapsedBefore.right),
      "收起后精确回到展开前的位置，收起态不跳",
    );

    stage().style.setProperty("--island-collapsed-scale", "0.89");
    stage().style.setProperty("--island-expanded-scale", "0.91");
    stage().style.setProperty("--island-scale", "0.91");
    await set({ expanded: true });
    const expectedZoomedW = Math.round(560 * 0.91);
    const expectedZoomedH = Math.round(306 * 0.91);
    await settled(() => near(island().getBoundingClientRect().width, expectedZoomedW) && near(island().getBoundingClientRect().height, expectedZoomedH));
    const zoomedExpanded = island().getBoundingClientRect();
    const zoomedLayer = box(".island__expanded");
    check(
      near(zoomedExpanded.right, stageRect.left + workRight) && near(zoomedLayer.left, zoomedExpanded.left) && near(zoomedLayer.right, zoomedExpanded.right),
      "非 100% 岛缩放（0.89/0.91）下贴右展开外壳与 zoom 内容层仍严格收边对齐",
    );
    await set({ expanded: false });
    stage().style.setProperty("--island-collapsed-scale", "1");
    stage().style.setProperty("--island-expanded-scale", "1");
    stage().style.setProperty("--island-scale", "1");
    await settled(() => near(island().getBoundingClientRect().width, 340) && near(island().getBoundingClientRect().height, 38));

    applyStageAlign({
      anchorX: 0,
      anchorY: 0,
      workLeft: (stageRect.width - 480) / 2,
      workTop: 0,
      workWidth: 480,
      workHeight: 260,
      clampX: true,
      clampY: false,
    });
    await set({ expanded: true });
    await settled(() => near(island().getBoundingClientRect().width, 480) && near(island().getBoundingClientRect().height, 260));
    check(
      near(box(".island__expanded").width, 480) && near(box(".island__expanded").height, 260),
      "面板请求宽高超过小屏或高缩放工作区时，外壳与内容层同步收缩进工作区",
    );

    applyStageAlign(null);
    await set({ expanded: false });
    await settled(() => near(island().getBoundingClientRect().width, 340) && near(island().getBoundingClientRect().left, stageRect.left + (stageRect.width - 340) / 2));

    results.textContent = `${messages.join("\n")}\n\n全部 ${messages.length} 项检查通过。`;
    results.dataset.result = "passed";
  } catch (error) {
    results.textContent = `${messages.join("\n")}\nFAIL ${String(error)}`;
    results.dataset.result = "failed";
    console.error(error);
  }
}

dockTo("bottom");
await act(async () => { createRoot(document.getElementById("fixture")!).render(<StrictMode><Fixture /></StrictMode>); });
if (automated) await runChecks();
else {
  Object.assign(globalThis, { IS_REACT_ACT_ENVIRONMENT: false });
  results.textContent = "演示：贴在屏幕底边的岛。加 ?test=1 运行检查。";
}
