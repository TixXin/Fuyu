import { act, StrictMode, useState, type CSSProperties } from "react";
import { createRoot } from "react-dom/client";
import { mockIPC } from "@tauri-apps/api/mocks";
import { emit } from "@tauri-apps/api/event";
import "../../../src/desktop/ui/styles/tokens.css";
import "../../../src/desktop/ui/windows/island/IslandApp";
import "../../../src/desktop/ui/windows/island/topEdge";
import { IslandShell } from "../../../src/desktop/ui/windows/island/IslandShell";
import { IslandResize } from "../../../src/desktop/ui/windows/island/resize/IslandResize";
import { useIslandResize } from "../../../src/desktop/ui/windows/island/resize/useIslandResize";
import { getResizeState, setResizeEditing } from "../../../src/desktop/ui/windows/island/resize/session";
import { islandPageSize } from "../../../src/desktop/ui/windows/island/pageSize";
import { DEFAULT_SETTINGS } from "../../../src/desktop/ui/lib/settings/settingsDefaults";
import type { IslandSettings } from "../../../src/desktop/ui/lib/settings/types";
import { animationsDone, until } from "../shared/pollUntil";
import { runChipsChecks, type ReportedRect } from "./resizeChipsChecks";

Object.assign(globalThis, { isTauri: true, IS_REACT_ACT_ENVIRONMENT: true });
Object.defineProperty(window.screen, "availWidth", { value: 1920 });
Object.defineProperty(window.screen, "availHeight", { value: 1080 });
const automated = new URLSearchParams(location.search).has("test");
const started: { widthSign: number; height: boolean; reach: { width: number; height: number } | null }[] = [];
const menuCommands: string[] = [];
let reportedRect: ReportedRect = null;
mockIPC((command, args) => {
  if (command === "list_plugin_views") return { views: [], status: [] };
  if (command === "get_qq_mail_state") return [];
  if (command === "start_island_resize") started.push(args as (typeof started)[number]);
  if (command === "set_island_overflow_rect") reportedRect = (args as { rect: ReportedRect }).rect;
  if (command.startsWith("plugin:menu|")) {
    menuCommands.push(command);
    if (command === "plugin:menu|new") return [1, "Menu"];
    return null;
  }
}, { shouldMockEvents: true });

let latest: IslandSettings = { ...DEFAULT_SETTINGS, panelWidth: 800, maxPanelHeight: 306, pageSizes: {}, collapsedWidthExtra: 0, collapsedEdgeResize: "hover" };
let setExpanded: (expanded: boolean) => void;
let setNotch: (notch: boolean) => void;
let applySettings: (next: IslandSettings) => void;
const NOTCH_GAP = 200;

function Fixture() {
  const [settings, setSettings] = useState(latest);
  const [expanded, changeExpanded] = useState(true);
  const [notch, changeNotch] = useState(false);
  setExpanded = changeExpanded;
  setNotch = changeNotch;
  applySettings = (next) => { latest = next; setSettings(next); };
  latest = settings;
  const pageSize = islandPageSize(settings, "music");
  const model = useIslandResize(settings, (action) => { setSettings((current) => { const next = typeof action === "function" ? action(current) : action; latest = next; return next; }); }, "music", pageSize, notch);
  return <div className="stage" style={{ "--collapsed-island-width": `${340 + settings.collapsedWidthExtra}px`, "--island-scale": 1, "--island-collapsed-scale": 1, "--island-expanded-scale": 1, "--expanded-island-width": `${pageSize.width}px`, "--expanded-island-height": `${pageSize.height}px`, "--island-top-fillet-size": 8 } as CSSProperties}>
    <IslandShell
      mode={expanded ? "expanded" : "collapsed"} page="music" isTucked={false}
      isDetached={false} showTitle={false}
      showCollapsedText appearanceMode="classic" nativeGlassState="disabled" hoverGrow="none"
      features={{ todo: true, music: true, clipboard: true, shelf: true, qq: true, wechat: true, qqMail: true, agents: true, translation: true, calendar: true, screenshots: true } as never}
      onOpenPage={() => {}}
      onPageChange={() => {}} onWindowDragStart={() => {}} onCollapse={() => {}}
      onResetPosition={() => {}} minimizesToTray onMinimize={() => {}} onOpenSettings={() => {}} onOpenTranslator={() => {}} onTuck={() => {}} onReveal={() => {}} pageDigitModifiers="Alt" hoverSwitchPage={false} hoverSwitchDelayMs={0}
      resize={<IslandResize model={model} expanded={expanded} enabled barEdges={settings.collapsedEdgeResize} barBadge={settings.collapsedResizeBadge} size={pageSize} extra={settings[model.barKey]} barWidth={notch ? (wing) => NOTCH_GAP + 2 * wing : undefined} />}>
      <span>待办清单</span>
    </IslandShell>
  </div>;
}

const messages: string[] = [];
function check(condition: unknown, label: string) {
  if (!condition) throw new Error(label);
  messages.push(`PASS ${label}`);
}
const q = <T extends Element = HTMLElement>(selector: string) => document.querySelector<T>(selector);
const islandBox = () => q(".island")!.getBoundingClientRect();
const root = () => q(".island-resize")!;
const badge = () => q(".island-resize__badge")!;
const last = () => started[started.length - 1];
const topAt = (x: number, y: number) => document.elementFromPoint(x, y) ?? q(".island")!;
const hover = (x: number, y: number, altKey = false) => act(async () => {
  topAt(x, y).dispatchEvent(new PointerEvent("pointermove", { bubbles: true, clientX: x, clientY: y, altKey }));
});
const pressAt = async (x: number, y: number) => {
  const event = new PointerEvent("pointerdown", { bubbles: true, cancelable: true, button: 0, clientX: x, clientY: y });
  await act(async () => { topAt(x, y).dispatchEvent(event); });
  return event;
};
const press = (element: Element) => {
  const rect = element.getBoundingClientRect();
  return pressAt(rect.left + rect.width / 2, rect.top + rect.height / 2);
};
const cursor = () => document.documentElement.dataset.islandResizeCursor;
const resize = (width: number, height: number, done: boolean, collapsed = false) => act(async () => {
  await emit("island-resize", { width, height, collapsed, done });
});
const size = () => latest.pageSizes.music;
const results = document.getElementById("results")!;

async function runChecks() {
  try {
    let box = islandBox();
    const edgeX = box.right - 4;
    const edgeY = box.top + 140;
    await hover(edgeX, edgeY);
    const under = document.elementFromPoint(edgeX, edgeY);
    check(under && !under.closest(".island-resize") && under.closest(".island__expanded"), "鼠标刚碰到右边时，点下去给的是面板内容，不是改尺寸");
    check(!root().classList.contains("glow-r"), "刚碰到时边还没亮");
    const early = await pressAt(edgeX, edgeY);
    check(!early.defaultPrevented && started.length === 0, "边还没亮时按下不开始改尺寸");
    await until(() => root().classList.contains("glow-r"));
    check(root().classList.contains("glow-r") && root().classList.contains("half-l"), "停一下后右边亮、对侧半亮");
    const cover = document.createElement("div");
    cover.style.cssText = "position:fixed;inset:0;z-index:9999";
    document.body.append(cover);
    await hover(edgeX, edgeY + 1);
    check(cursor() === "ew-resize", "亮了之后指针变成左右箭头，上面压着透明层也一样");
    await pressAt(edgeX, edgeY);
    check(last()?.widthSign === 1 && last()?.height === false && last()?.reach === null, "拖右边只改宽度，不临时放大窗口");
    await resize(84, 0, false);
    await until(() => size()?.width === 884);
    check(size()?.width === 884 && size()?.height === 306, "拖动按左右一起变算宽度");
    check(badge().classList.contains("is-shown") && badge().textContent?.includes("884 × 306"), "拖动时显示尺寸");
    await resize(236, 0, false);
    await until(() => size()?.width === 1040);
    check(size()?.width === 1040 && badge().textContent?.includes("宽"), "靠近档位时吸到 1040 并写出档位名");
    await resize(236, 0, true);
    await until(() => getResizeState().drag === null);
    check(getResizeState().drag === null && !root().classList.contains("glow-r"), "松手后结束拖动、光收起");
    check(cursor() === undefined, "松手结束拖动后指针恢复正常");

    box = islandBox();
    await hover(box.left + box.width / 2, box.bottom - 10);
    const grab = q(".island-resize__grab")!;
    check(getComputedStyle(grab).pointerEvents === "auto", "鼠标到底部中间时出现拉环");
    await hover(box.left + box.width / 2 - 30, box.bottom - 4);
    await hover(box.left + box.width / 2, box.bottom - 10);
    await new Promise((done) => setTimeout(done, 250));
    check(root().classList.contains("is-near-grab"), "边的亮灭变化后拉环还在");
    await press(grab);
    check(last()?.widthSign === 1 && last()?.height === true, "拉环同时改宽高");
    check(root().classList.contains("glow-l") && root().classList.contains("glow-r") && root().classList.contains("glow-b"), "拖拉环时会变的三条边都亮");
    await resize(0, 254, true);
    await until(() => size()?.height === 560);
    check(size()?.height === 560 && size()?.width === 1040, "往下拉到 560 吸住");

    box = islandBox();
    await hover(box.right - 20, box.bottom - 20);
    const knob = q(".island-resize__knob--r")!;
    check(getComputedStyle(knob).pointerEvents === "auto", "鼠标到右下角时出现旋钮");
    await press(knob);
    check(last()?.reach?.width === 1040 && last()?.reach?.height === 560, "拖旋钮时让窗口临时放大到能装下最大一档（宽大 1040 × 560）");
    await resize(-550, -310, false);
    await until(() => size()?.width === 480);
    check(size()?.width === 480 && size()?.height === 240 && badge().textContent?.includes("紧凑"), "旋钮靠近预设时整档吸到紧凑");
    await resize(-550, -310, true);
    await until(() => getResizeState().drag === null);
    await until(() => animationsDone(q(".island")!), 2000);
    box = islandBox();
    const bottomX = box.left + 80;
    await hover(bottomX, box.bottom - 4);
    await until(() => root().classList.contains("glow-b"));
    await hover(bottomX, box.bottom - 3);
    check(cursor() === "ns-resize", "停在底边后指针变成上下箭头");
    await hover(bottomX, box.bottom - 12);
    await until(() => !root().classList.contains("glow-b"));
    check(cursor() === undefined, "移出底边亮起区后指针恢复正常");
    await hover(bottomX, box.bottom - 4);
    await until(() => root().classList.contains("glow-b"));
    await hover(bottomX, box.bottom - 3);
    check(cursor() === "ns-resize", "再次停在底边后指针变成上下箭头");
    await hover(box.left + box.width / 2, box.bottom - 8);
    await hover(box.left + box.width / 2, box.bottom - 7);
    check(cursor() === "move", "从底边直接移到拉环时指针切到移动而不是卡在上下箭头");
    await hover(bottomX, box.bottom - 4);
    await until(() => root().classList.contains("glow-b"));
    await hover(bottomX, box.bottom - 3);
    check(cursor() === "ns-resize", "触发穿透前底边指针为上下箭头");
    await act(async () => { await emit("island-hover-changed", false); });
    await until(() => cursor() === undefined && !root().classList.contains("glow-b"), 1000);
    check(cursor() === undefined && !root().classList.contains("glow-b"), "指针移出岛触发穿透后清除改尺寸指针和边光");

    await act(async () => setResizeEditing(true));
    const chips = [...document.querySelectorAll<HTMLButtonElement>(".island-resize__chips button")].map((button) => button.textContent);
    check(chips.join(",") === "紧凑,默认,宽大,完成", "调整模式有三档和完成");
    check(document.querySelectorAll(".island-resize__bead").length === 5 && !q(".island-resize__grab"), "调整模式换成五个圆点，拉环收起");
    await act(async () => [...document.querySelectorAll<HTMLButtonElement>(".island-resize__chips button")].find((button) => button.textContent === "宽大")!.click());
    check(size()?.width === 1040 && size()?.height === 560, "点「宽大」直接换档");
    await act(async () => { window.dispatchEvent(new KeyboardEvent("keydown", { key: "ArrowLeft", shiftKey: true })); });
    check(size()?.width === 1000, "Shift + 方向键每次 40");
    await act(async () => { window.dispatchEvent(new KeyboardEvent("keydown", { key: "Escape" })); });
    check(!getResizeState().editing && size()?.width === 480 && size()?.height === 240, "Esc 退出并撤销这次的改动");

    menuCommands.length = 0;
    const headerButton = q(".island__header .icon-button") ?? q(".island__header .dot-button");
    check(headerButton !== null, "展开岛顶栏有交互按钮");
    const buttonMenuEvent = new MouseEvent("contextmenu", { bubbles: true, cancelable: true });
    await act(async () => { headerButton!.dispatchEvent(buttonMenuEvent); });
    check(!buttonMenuEvent.defaultPrevented && menuCommands.length === 0, "右键顶栏交互按钮不弹出原生调整大小菜单");

    const blankHeader = q(".island__collapse-target");
    check(blankHeader !== null, "展开岛顶栏有空白收起区");
    const blankMenuEvent = new MouseEvent("contextmenu", { bubbles: true, cancelable: true });
    await act(async () => { blankHeader!.dispatchEvent(blankMenuEvent); });
    await until(() => menuCommands.includes("plugin:menu|new"), 1000);
    check(blankMenuEvent.defaultPrevented && menuCommands.includes("plugin:menu|new"), "右键顶栏空白区照常弹出原生调整大小菜单");

    await until(() => animationsDone(q(".island")!), 2000);
    box = islandBox();
    const collapseBottomX = box.left + 80;
    await hover(collapseBottomX, box.bottom - 4);
    await until(() => root().classList.contains("glow-b"));
    await hover(collapseBottomX, box.bottom - 3);
    check(cursor() === "ns-resize", `收起前面板底边指针为上下箭头（实际 ${String(cursor())}，class ${root().className}）`);
    await act(async () => setExpanded(false));
    check(cursor() === undefined, "面板收起时清除展开态留下的改尺寸指针");
    check(!q(".island-resize__grab") && document.querySelectorAll(".island-resize__cap").length === 2, "折叠岛只有两端的小拉环");
    await until(() => Math.abs(islandBox().width - 340) < 0.5 && animationsDone(q(".island")!), 2000);
    box = islandBox();
    await hover(box.left + box.width / 2, box.top + 15);
    check(getComputedStyle(q(".island-resize__cap--r")!).opacity === "0", "鼠标在折叠岛中间时不出小拉环");
    await hover(box.left + 4, box.top + 15);
    const armStart = performance.now();
    await until(() => root().classList.contains("glow-l"));
    const capOpacity = () => getComputedStyle(q(".island-resize__cap--l")!).opacity;
    await until(() => capOpacity() === "1");
    check(!q(".island-resize__glow") && root().classList.contains("glow-l") && capOpacity() === "1", `折叠岛的边亮起时只亮小拉环，不再并排多一条亮线（${Math.round(performance.now() - armStart)}ms，class「${root().className}」，拉环不透明度 ${capOpacity()}）`);
    const shell = q(".island")!;
    shell.style.setProperty("--island-hover-grow-x", "18px");
    await until(() => islandBox().width - box.width > 17.5, 1000);
    const grown = islandBox();
    const capBox = q(".island-resize__cap--r")!.getBoundingClientRect();
    check(grown.width - box.width > 17.5 && capBox.right <= box.right - 6 + 0.5, `悬停把岛撑宽 18px 时，小拉环留在没撑宽时的范围里，原生侧不会把它当成岛外（box.right ${box.right}，grown.width ${grown.width}，capBox.right ${capBox.right}）`);
    await hover(capBox.left + 2, capBox.top + capBox.height / 2);
    await hover(capBox.left + 2, capBox.top + capBox.height / 2 + 1);
    check(root().classList.contains("is-near-cap-r") && cursor() === "ew-resize", "撑宽时鼠标到小拉环上，拉环出现、指针变成左右箭头");
    shell.style.setProperty("--island-hover-grow-x", "0.000px");
    await hover(box.left + box.width / 2, 590);
    await until(() => Math.abs(islandBox().width - box.width) < 0.5 && !root().className.includes("is-near") && !root().className.includes("glow"), 2000);
    await until(() => !badge().classList.contains("is-shown"), 2000);
    check(!badge().classList.contains("is-shown"), "松手一会儿后尺寸标签收起");
    await resize(400, 0, true, true);
    await until(() => latest.collapsedWidthExtra === 400);
    check(latest.collapsedWidthExtra === 400, "拖折叠岛边缘能拉过原来的 +180");
    await resize(5000, 0, true, true);
    await until(() => latest.collapsedWidthExtra === 1920 - 4 - 24 - 340);
    check(latest.collapsedWidthExtra === 1552, "拉过头停在 1920 宽的显示器放得下的宽度（缩放 1 时 +1552）");
    await resize(-1552, 0, true, true);
    await until(() => latest.collapsedWidthExtra === 0 && !badge().classList.contains("is-shown") && Math.abs(islandBox().width - 340) < 0.5 && animationsDone(q(".island")!), 2000);

    await act(async () => setNotch(true));
    check(document.querySelectorAll(".island-resize__cap").length === 2, "刘海形态下折叠岛两端也有小拉环");
    const capR = q(".island-resize__cap--r")!.getBoundingClientRect();
    await hover(capR.left + 2, capR.top + capR.height / 2);
    await hover(capR.left + 2, capR.top + capR.height / 2 + 1);
    check(root().classList.contains("is-near-cap-r") && cursor() === "ew-resize", "刘海形态下鼠标到右端，拉环出现、指针变成左右箭头");
    await pressAt(capR.left + 2, capR.top + capR.height / 2);
    check(last()?.widthSign === 1 && last()?.height === false, "刘海形态下拖右端只改宽度");
    const notchMax = Math.floor((1920 - 4 - 24 - 240) / 2);
    const ghosts = [...document.querySelectorAll<HTMLElement>(".island-resize__ghost--bar")].map((ghost) => Math.round(ghost.getBoundingClientRect().width));
    check(ghosts.join(",") === `${NOTCH_GAP + 200},${NOTCH_GAP + 260},${NOTCH_GAP + 2 * notchMax}`, `拖动时虚线轮廓是刘海加两侧 100 / 130 / ${notchMax} 的整岛宽度（${ghosts.join(",")}）`);
    await resize(56, 0, false, true);
    await until(() => latest.notchWingMax === 130);
    check(latest.notchWingMax === 130 && latest.collapsedWidthExtra === 0, "整岛拉宽 56 时每侧加 28，吸到两侧最宽 130，不动折叠岛宽度");
    check(badge().textContent?.includes("两侧最宽 130") && badge().textContent?.includes("+60"), `尺寸标签写两侧最宽和档位（${badge().textContent}）`);
    await resize(260, 0, true, true);
    await until(() => getResizeState().drag === null);
    check(latest.notchWingMax === 230, "刘海两侧能拉过原来的 170 上限（到 230）");
    await resize(3000, 0, true, true);
    await until(() => getResizeState().drag === null);
    check(latest.notchWingMax === notchMax, `拉过头停在 1920 宽的显示器放得下的两侧上限 ${notchMax}`);
    await act(async () => setResizeEditing(true));
    const notchChips = [...document.querySelectorAll<HTMLButtonElement>(".island-resize__chips button")].map((button) => button.textContent);
    check(notchChips.join(",") === "默认,+60,最大,完成", `刘海形态的调整模式按两侧宽度分档（${notchChips.join(",")}）`);
    await act(async () => { window.dispatchEvent(new KeyboardEvent("keydown", { key: "ArrowLeft", shiftKey: true })); });
    check(latest.notchWingMax === notchMax - 20, "Shift + 方向键让整岛窄 40，也就是每侧 20");
    await act(async () => { window.dispatchEvent(new KeyboardEvent("keydown", { key: "Escape" })); });
    check(!getResizeState().editing && latest.notchWingMax === notchMax, "Esc 撤销这次对两侧宽度的改动");
    await act(async () => setNotch(false));
    check(badge().textContent?.includes("收起时宽度 0"), "离开刘海形态后拉环改回折叠岛宽度");
    await until(() => !badge().classList.contains("is-shown") && !root().className.includes("is-near"), 2000);

    const wait = (ms: number) => new Promise((done) => setTimeout(done, ms));
    const quiet = () => !root().className.includes("glow") && !root().className.includes("is-near");
    const endDrag = async () => {
      await resize(0, 0, true, true);
      await until(() => getResizeState().drag === null);
      await until(() => !badge().classList.contains("is-shown") && quiet(), 2000);
    };
    check(DEFAULT_SETTINGS.collapsedEdgeResize === "alt" && DEFAULT_SETTINGS.collapsedResizeBadge, "默认是按住 Alt 才出提示线，拖动时显示宽度");

    await act(async () => applySettings({ ...latest, collapsedEdgeResize: "alt" }));
    box = islandBox();
    await hover(box.left + 4, box.top + 15);
    await hover(box.left + 4, box.top + 16);
    await wait(300);
    check(quiet() && !q(".island-resize__cap") && cursor() === undefined, `按住 Alt 模式下不按 Alt 时边缘什么都不出（class「${root().className}」）`);
    let before = started.length;
    const noAlt = await pressAt(box.left + 4, box.top + 16);
    check(!noAlt.defaultPrevented && started.length === before, "不按 Alt 时在边缘按下不开始调宽");
    await hover(box.left + 4, box.top + 15, true);
    await hover(box.left + 4, box.top + 16, true);
    await until(() => root().classList.contains("glow-l"));
    check(root().classList.contains("glow-l") && document.querySelectorAll(".island-resize__cap").length === 2, "按住 Alt 移到边缘后提示线亮起、两端拉环出现");
    await hover(box.left + 4, box.top + 16, true);
    await pressAt(box.left + 4, box.top + 16);
    check(started.length === before + 1 && last()?.widthSign === -1, "按住 Alt 时在左边缘按下开始调宽");
    await endDrag();
    await hover(box.left + 4, box.top + 15);
    await wait(50);
    check(quiet() && !q(".island-resize__cap"), "松开 Alt 后提示线和拉环收起");

    await act(async () => applySettings({ ...latest, collapsedEdgeResize: "hold" }));
    await hover(box.right - 4, box.top + 15);
    await wait(300);
    check(quiet() && !q(".island-resize__cap"), "长按模式下鼠标停在边缘不出提示线");
    before = started.length;
    await pressAt(box.right - 4, box.top + 15);
    await wait(80);
    check(started.length === before && getResizeState().drag === null, "长按模式下刚按下还不开始调宽");
    await until(() => started.length === before + 1, 1000);
    check(last()?.widthSign === 1 && getResizeState().drag !== null && root().classList.contains("glow-r") && badge().classList.contains("is-shown"), "在右边缘按住不动一会儿后开始调宽，提示线和宽度标签出现");
    await endDrag();
    before = started.length;
    await pressAt(box.right - 4, box.top + 15);
    await hover(box.right - 30, box.top + 15);
    await wait(400);
    check(started.length === before, "长按模式下按下后马上移开不调宽（留给移动岛）");
    await act(async () => { window.dispatchEvent(new PointerEvent("pointerup", { bubbles: true })); });

    await act(async () => applySettings({ ...latest, collapsedEdgeResize: "hover", collapsedResizeBadge: false }));
    await hover(box.left + 4, box.top + 15);
    await until(() => root().classList.contains("glow-l"));
    await hover(box.left + 4, box.top + 16);
    await pressAt(box.left + 4, box.top + 16);
    await resize(60, 0, false, true);
    await wait(50);
    check(getResizeState().drag !== null && !badge().classList.contains("is-shown"), "关掉「拖动时显示宽度」后拖动时不出宽度标签");
    await endDrag();
    await act(async () => setExpanded(true));
    await act(async () => setResizeEditing(true));
    check(badge().classList.contains("is-shown"), "这个开关不影响展开面板和调整模式的尺寸标签");
    await act(async () => { window.dispatchEvent(new KeyboardEvent("keydown", { key: "Escape" })); });
    await act(async () => { setExpanded(false); applySettings({ ...latest, collapsedResizeBadge: true, collapsedEdgeResize: "off" }); });
    await until(() => !badge().classList.contains("is-shown"), 2000);

    check(!q(".island-resize__cap") && !q(".island-resize__edge"), "「边缘拖动调宽」选关闭时折叠岛不挂边缘和两端的拉环");
    await hover(box.left + 4, box.top + 15);
    await hover(box.right - 4, box.top + 15);
    await new Promise((done) => setTimeout(done, 300));
    check(!root().className.includes("glow") && !root().className.includes("is-near") && cursor() === undefined, `选关闭时鼠标停在折叠岛边缘不出提示线、指针不变（class「${root().className}」）`);
    before = started.length;
    const offPress = await pressAt(box.right - 4, box.top + 15);
    check(!offPress.defaultPrevented && started.length === before && !badge().classList.contains("is-shown"), "选关闭时在边缘按下不开始调宽、不出宽度标签");
    await act(async () => setResizeEditing(true));
    check(document.querySelectorAll(".island-resize__bead").length === 2, "选关闭时右键「调整大小」照样进调整模式");
    await act(async () => { window.dispatchEvent(new KeyboardEvent("keydown", { key: "Escape" })); });
    await act(async () => setExpanded(true));
    check(document.querySelectorAll(".island-resize__edge").length === 3 && q(".island-resize__grab"), "选关闭时展开面板的拖边和拉环不受影响");
    await act(async () => { setExpanded(false); applySettings({ ...latest, collapsedEdgeResize: "hover" }); });
    check(document.querySelectorAll(".island-resize__cap").length === 2, "改回悬停后两端拉环回来");
    await runChipsChecks({ check, reported: () => reportedRect, settings: () => latest, applySettings: (next) => applySettings(next) });

    cover.remove();
    results.textContent = `${messages.join("\n")}\n\n全部 ${messages.length} 项检查通过。`;
    results.dataset.result = "passed";
  } catch (error) {
    results.textContent = `${messages.join("\n")}\nFAIL ${String(error)}`;
    results.dataset.result = "failed";
    console.error(error);
  }
}

document.documentElement.dataset.islandTopEdge = "attached";
await act(async () => { createRoot(document.getElementById("fixture")!).render(<StrictMode><Fixture /></StrictMode>); });
if (automated) await runChecks();
else {
  Object.assign(globalThis, { IS_REACT_ACT_ENVIRONMENT: false });
  results.textContent = "演示：拉环、捏边、旋钮和调整模式。加 ?test=1 运行检查。";
}
