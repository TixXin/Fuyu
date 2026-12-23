import { useState, type CSSProperties } from "react";
import { createRoot } from "react-dom/client";
import { flushSync } from "react-dom";
import { mockIPC, mockWindows } from "@tauri-apps/api/mocks";
import "../../../src/desktop/ui/styles/tokens.css";
import "../../../src/desktop/ui/windows/island/IslandApp";
import "../../../src/desktop/ui/windows/island/IslandTopEdge.css";
import { IslandShell } from "../../../src/desktop/ui/windows/island/IslandShell";
import { getIslandStageStyle } from "../../../src/desktop/ui/windows/island/stageStyle";
import { useIslandGlass } from "../../../src/desktop/ui/windows/island/useIslandGlass";
import { withBuiltinTheme } from "../../../src/desktop/ui/lib/theme/builtinThemes";
import { islandMotionVariables } from "../../../src/desktop/ui/lib/theme/islandMotion";
import { DEFAULT_SETTINGS } from "../../../src/desktop/ui/lib/settings/settingsDefaults";
import type { IslandSettings } from "../../../src/desktop/ui/lib/settings/types";

Object.assign(globalThis, { isTauri: true });
mockIPC((command) => {
  if (command === "list_plugin_views") return { views: [], status: [] };
  if (command === "get_qq_mail_state") return [];
}, { shouldMockEvents: true });
mockWindows("main");

const query = new URLSearchParams(location.search);
const themed = withBuiltinTheme(DEFAULT_SETTINGS, "liquidAurora");
const settings: IslandSettings = {
  ...themed,
  glassBackdrop: "none",
  glassRim: query.get("rim") !== "0",
  islandCornerShape: query.get("shape") === "round" ? "round" : "squircle",
  islandCornerRadius: Number(query.get("radius") ?? themed.islandCornerRadius),
  islandMotion: (query.get("motion") ?? themed.islandMotion) as IslandSettings["islandMotion"],
};
const collapsedWidth = Number(query.get("width") ?? 82);
let setMode: (mode: "expanded" | "collapsed") => void;

function Probe() {
  const [mode, change] = useState<"expanded" | "collapsed">("collapsed");
  setMode = change;
  const { glass, glassStyle } = useIslandGlass({ settings, background: settings.islandBackgroundColor, accent: null, cover: null, mode, isTucked: false, quiet: false, reducedMotion: false });
  const style = {
    ...getIslandStageStyle(settings, mode, collapsedWidth, 306, 560),
    ...islandMotionVariables(settings.islandMotion, mode === "collapsed" ? "close" : "open", false, settings.islandBounce, settings.islandMotionSpeed),
    "--island-anchor-offset-y": "20px",
    ...glassStyle,
  } as CSSProperties;
  return <main className="stage" style={style}>
    <IslandShell
      mode={mode} page="todo" isTucked={false} isDetached showTitle={false}
      showCollapsedText appearanceMode="liquidGlass" nativeGlassState="css-fallback" glass={glass}
      features={{ todo: true, music: true, clipboard: true, shelf: true, qq: true, wechat: true, qqMail: true, agents: true, translation: true, calendar: true, screenshots: true } as never}
      onOpenPage={() => {}} onPageChange={() => {}} onWindowDragStart={() => {}} onCollapse={() => {}}
      onResetPosition={() => {}} minimizesToTray onMinimize={() => {}} onOpenSettings={() => {}} onOpenTranslator={() => {}} onTuck={() => {}} onReveal={() => {}} pageDigitModifiers="Alt" hoverSwitchPage={false} hoverSwitchDelayMs={0}>
      <span>待办清单</span>
    </IslandShell>
  </main>;
}

createRoot(document.getElementById("root")!).render(<Probe />);
const island = () => document.querySelector<HTMLElement>(".island")!;
function plant() {
  const { right, top, height } = island().getBoundingClientRect();
  const line = document.createElement("div");
  line.id = "planted";
  line.style.cssText = `position:fixed;left:${right}px;top:${top}px;width:1px;height:${height}px;background:var(--color-text)`;
  island().parentElement!.append(line);
}
Object.assign(window, {
  rimProbe: {
    ready: () => Boolean(document.querySelector(".island")),
    mode: (mode: "expanded" | "collapsed") => flushSync(() => setMode(mode)),
    moving: () => island().getAnimations().some((animation) => animation instanceof CSSTransition && animation.playState === "running"),
    box: () => { const { x, y, width, height } = island().getBoundingClientRect(); return { x, y, width, height, dpr: devicePixelRatio, rim: getComputedStyle(island(), "::after").clipPath.slice(0, 6), fillet: getComputedStyle(island()).getPropertyValue("--island-top-fillet").slice(0, 60), animation: getComputedStyle(island(), "::after").animationName }; },
    plant,
    repaint: () => new Promise<void>((done) => {
      document.getElementById("planted")?.remove();
      const root = document.getElementById("root")!;
      root.style.display = "none";
      requestAnimationFrame(() => requestAnimationFrame(() => { root.style.display = ""; requestAnimationFrame(() => requestAnimationFrame(() => done())); }));
    }),
    renderer: () => { const gl = document.createElement("canvas").getContext("webgl"); const info = gl?.getExtension("WEBGL_debug_renderer_info"); return `${navigator.userAgent.match(/(Edg|Chrome)\/[\d.]+/g)?.join(" ")} | ${gl && info ? gl.getParameter(info.UNMASKED_RENDERER_WEBGL) : "no webgl"}`; },
  },
});
