import { act, StrictMode, useEffect, useMemo, useState, type CSSProperties } from "react";
import { createRoot } from "react-dom/client";
import { mockIPC } from "@tauri-apps/api/mocks";
import type { IslandSurfaceSnapshot } from "@fuyu/plugin-services";
import "../../../src/desktop/ui/styles/tokens.css";
import "../../../src/desktop/ui/windows/island/IslandApp";
import { IslandShell } from "../../../src/desktop/ui/windows/island/IslandShell";
import { composeIslandStageStyle, resolveSurfaceTint } from "../../../src/desktop/ui/windows/island/stageStyle";
import { normalizeSettings } from "../../../src/desktop/ui/lib/settings/settings";
import { DEFAULT_PLUGIN_SURFACE_PREFS_STATE } from "../../../src/desktop/ui/lib/plugin-surface-prefs/prefs";
import { mapSurfaceSnapshot } from "../../../src/desktop/ui/features/plugin-kernel/islandSurfaceBridge";
import { setActiveSurfaceSideRows, setActiveSurfaceTrail } from "../../../src/desktop/ui/features/plugin-kernel/plugin/surfaceAmbientViews";
import { windowSlots } from "../../../src/desktop/ui/features/plugin-kernel/slots";
import { useIslandAction, useIslandContributions } from "../../../src/desktop/ui/features/plugin-kernel/useIslandContributions";
import { contrastRatio } from "../../../src/desktop/ui/features/media/coverColor";
import { isLightIsland } from "../../../src/desktop/ui/utils/color";

Object.assign(globalThis, { isTauri: true, IS_REACT_ACT_ENVIRONMENT: true });
const automated = new URLSearchParams(location.search).has("test");

mockIPC((command) => {
  if (command === "list_plugin_views") return { views: [], status: [] };
  if (command === "get_qq_mail_state") return [];
}, { shouldMockEvents: true });

const PLUGIN = "@alice/cal";
const OWN_PAGE = "cal-own-page";
const registry = windowSlots("island");
registry.add("island.page/v1", { id: OWN_PAGE, title: "日历插件", component: () => <span>日历插件页</span> }, PLUGIN, { external: true });

type ViewState = {
  mode: "collapsed" | "expanded";
  side: "left" | null;
  light: boolean;
  appearanceMode: "classic" | "liquidGlass";
  collapsedWidth: number;
  snapshot: IslandSurfaceSnapshot | null;
};

const NOW = 100_000;
const FULL_SNAPSHOT: IslandSurfaceSnapshot = {
  at: NOW,
  dnd: false,
  demotions: {},
  plugins: [
    {
      plugin: PLUGIN,
      line: { text: "产品评审会即将开始 14:00 会议室 A", level: "active", lane: "active", priority: 32, updatedAt: NOW, expiresAt: NOW + 60_000 },
      glow: null,
      progress: null,
      hoverCard: null,
      reveal: null,
      hold: null,
      trail: { icon: "video", label: "加入会议", command: "join-meeting", tone: "success", updatedAt: NOW, expiresAt: null },
      sideRow: { icon: "calendar", text: "14:00 评审会议", label: "下场会议 14:00", command: "open-meeting", tone: "accent", updatedAt: NOW, expiresAt: null },
      badge: { page: OWN_PAGE, text: "3", label: "3 条提醒", tone: "warning", updatedAt: NOW, expiresAt: null },
      tint: { color: "#ffffff", strength: 0.4, updatedAt: NOW, expiresAt: null },
      demotion: null,
    },
    {
      plugin: "@bob/spoof",
      line: null,
      glow: null,
      progress: null,
      hoverCard: null,
      reveal: null,
      hold: null,
      trail: null,
      sideRow: null,
      badge: { page: "settings", text: "9", label: "伪造更新", tone: "danger", updatedAt: NOW, expiresAt: null },
      tint: null,
      demotion: null,
    },
  ],
};

let change: (next: Partial<ViewState>) => void;
const ranCommands: string[] = [];
const openedPages: string[] = [];

function ActionSink({ id, command }: { id: string; command: string }) {
  useIslandAction(id, () => {
    ranCommands.push(command);
  });
  return null;
}

function Fixture() {
  const [state, setState] = useState<ViewState>({
    mode: "collapsed",
    side: null,
    light: false,
    appearanceMode: "classic",
    collapsedWidth: 240,
    snapshot: FULL_SNAPSHOT,
  });
  change = (next) => setState((cur) => ({ ...cur, ...next }));

  const ownedPagesByPlugin = useMemo(() => new Map([[PLUGIN, new Set([OWN_PAGE])]]), []);
  const pagesByPlugin = useMemo(() => new Map([[PLUGIN, OWN_PAGE]]), []);
  const mapped = useMemo(
    () => mapSurfaceSnapshot(state.snapshot, DEFAULT_PLUGIN_SURFACE_PREFS_STATE, { now: NOW, pagesByPlugin, ownedPagesByPlugin }),
    [state.snapshot, pagesByPlugin, ownedPagesByPlugin],
  );

  useIslandContributions("plugin-kernel", "test.surface-ambient", mapped.contributions);
  useEffect(() => {
    setActiveSurfaceTrail(mapped.activeTrail);
    setActiveSurfaceSideRows(mapped.sideRows);
    return () => {
      setActiveSurfaceTrail(null);
      setActiveSurfaceSideRows([]);
    };
  }, [mapped.activeTrail, mapped.sideRows]);

  const baseSettings = useMemo(
    () =>
      normalizeSettings({
        appearanceMode: state.appearanceMode,
        themeMode: state.light ? "light" : "dark",
        islandBackgroundColor: state.light ? "#f2f2f5" : "#111114",
        darkBackgroundColor: "#111114",
        lightBackgroundColor: "#f2f2f5",
        opacity: 96,
      }),
    [state.appearanceMode, state.light],
  );

  const styleContrib = mapped.contributions.find((item) => item.kind === "style");
  const tintInfo = styleContrib && styleContrib.kind === "style"
    ? resolveSurfaceTint(
        {
          tint: styleContrib.tint ?? null,
          ...(styleContrib.tintStrength !== undefined ? { tintStrength: styleContrib.tintStrength } : {}),
          ...(styleContrib.tintSource !== undefined ? { tintSource: styleContrib.tintSource } : {}),
        },
        baseSettings,
        state.light,
      )
    : null;

  const stageStyle = useMemo(
    () =>
      composeIslandStageStyle({
        look: baseSettings,
        settings: baseSettings,
        mode: state.mode,
        collapsedIslandWidth: state.collapsedWidth,
        collapsedIslandHeight: 38,
        expandedIslandHeight: 240,
        expandedIslandWidth: 460,
        accent: state.light ? "#0a7fd1" : "#74d6ff",
        devicePixelRatio: 1,
        fadeEdge: null,
        reducedMotion: true,
        fullTopStrip: false,
        ringExtra: 0,
        islandOpacity: 1,
        popupDragHeight: null,
        styleVars: {},
        glassStyle: {} as CSSProperties,
        surfaceTint: tintInfo,
      }),
    [baseSettings, state.mode, state.collapsedWidth, state.light, tintInfo],
  );

  return (
    <div
      className={`stage${state.light ? " island-light" : ""}`}
      data-surface-tinted={tintInfo ? "true" : undefined}
      data-tint-bg={tintInfo?.backgroundHex ?? ""}
      style={stageStyle}
    >
      {Object.entries(mapped.actions).map(([id, binding]) => (
        <ActionSink key={id} id={id} command={`${binding.plugin}:${binding.command}`} />
      ))}
      <IslandShell
        mode={state.mode}
        page="todo"
        isTucked={false}
        isDetached
        side={state.side}
        showTitle={false}
        showCollapsedText
        appearanceMode={state.appearanceMode}
        nativeGlassState="disabled"
        features={{ todo: true, music: false, clipboard: false, shelf: false, qq: false, wechat: false, qqMail: false, agents: false, translation: false, calendar: false, screenshots: false, timer: false }}
        onOpenPage={(page) => openedPages.push(page)}
        onPageChange={() => {}}
        onWindowDragStart={() => {}}
        onCollapse={() => {}}
        onResetPosition={() => {}}
        minimizesToTray
        onMinimize={() => {}}
        onOpenSettings={() => {}}
        onOpenTranslator={null}
        onTuck={() => {}}
        onReveal={() => {}}
        pageDigitModifiers="Alt"
        hoverSwitchPage={false}
        hoverSwitchDelayMs={0}
      >
        <span>待办清单</span>
      </IslandShell>
    </div>
  );
}

const messages: string[] = [];
const check = (cond: unknown, label: string) => {
  if (!cond) throw new Error(label);
  messages.push(`PASS ${label}`);
};
const set = (next: Partial<ViewState>) => act(async () => { change(next); });
const results = document.getElementById("results")!;

async function runChecks() {
  try {
    const bar = document.querySelector<HTMLElement>(".island__collapsed")!;
    const trailBtn = document.querySelector<HTMLButtonElement>(".plugin-surface-trail")!;
    check(Boolean(trailBtn) && trailBtn.getAttribute("aria-label") === "加入会议", "收起条行尾按钮正确渲染并带无障碍标签");
    const barRect = bar.getBoundingClientRect();
    const trailRect = trailBtn.getBoundingClientRect();
    check(trailRect.left >= barRect.left && trailRect.right <= barRect.right && trailRect.height <= barRect.height, "240px 窄收起条下行尾按钮不溢出边界");

    openedPages.length = 0;
    ranCommands.length = 0;
    await act(async () => { trailBtn.click(); });
    check(ranCommands.includes(`${PLUGIN}:join-meeting`) && openedPages.length === 0, "点击行尾按钮触发插件命令且不误触展开");

    const stage = () => document.querySelector<HTMLElement>(".stage")!;
    const darkBg = stage().dataset.tintBg ?? "";
    check(stage().dataset.surfaceTinted === "true" && !isLightIsland(darkBg) && contrastRatio("#f8f6f0", darkBg) >= 7, `暗色主题传入 #ffffff 染色后自动校正对比度（底色 ${darkBg}）`);

    await set({
      light: true,
      snapshot: {
        ...FULL_SNAPSHOT,
        plugins: [
          {
            ...FULL_SNAPSHOT.plugins[0],
            tint: { color: "#000000", strength: 0.4, updatedAt: NOW + 1, expiresAt: null },
          },
          FULL_SNAPSHOT.plugins[1],
        ],
      },
    });
    const lightBg = stage().dataset.tintBg ?? "";
    check(isLightIsland(lightBg) && contrastRatio("#18181e", lightBg) >= 7, `浅色主题传入 #000000 染色后自动校正对比度（底色 ${lightBg}）`);

    await set({ appearanceMode: "liquidGlass", light: false, snapshot: FULL_SNAPSHOT });
    const glassBg = stage().dataset.tintBg ?? "";
    check(!isLightIsland(glassBg) && contrastRatio("#f8f6f0", glassBg) >= 7, `液态玻璃主题传入极亮色染色后自动校正对比度（底色 ${glassBg}）`);

    await set({ mode: "expanded", appearanceMode: "classic", light: false });
    const ownBadge = document.querySelector<HTMLElement>(`.dot-button[data-page="${OWN_PAGE}"] .dot-button__badge--text`);
    const ownBtn = document.querySelector<HTMLElement>(`.dot-button[data-page="${OWN_PAGE}"]`)!;
    const settingsDot = document.querySelector(".island-settings-button__dot");
    check(ownBadge?.textContent === "3" && !settingsDot, "页角标仅渲染在插件自有页上，越权标 settings 被彻底拒绝");
    const badgeRect = ownBadge!.getBoundingClientRect();
    const btnRect = ownBtn.getBoundingClientRect();
    check(badgeRect.left >= btnRect.left - 2 && badgeRect.right <= btnRect.right + 2, "页角标在页头按钮框内不溢出");

    await set({ mode: "collapsed", side: "left" });
    const sideRow = document.querySelector<HTMLElement>(`[data-side-item="plugin-surface:side:${PLUGIN}"]`)!;
    const sideBtn = sideRow.querySelector<HTMLButtonElement>(".plugin-surface-side-row")!;
    const sideRect = sideRow.getBoundingClientRect();
    const sideTextRect = sideRow.querySelector<HTMLElement>(".plugin-surface-side-row__text")!.getBoundingClientRect();
    check(Math.abs(sideRect.height - 28) < 1 && sideRect.width <= 44.5, `侧栏行固定高度 28px 且宽度不超 44px（${sideRect.width.toFixed(1)}x${sideRect.height.toFixed(1)}）`);
    check(sideTextRect.right <= sideRect.right + 0.5, "侧栏行超长短文字截断不溢出");

    ranCommands.length = 0;
    await act(async () => { sideBtn.click(); });
    check(ranCommands.includes(`${PLUGIN}:open-meeting`), "点击侧栏行正确触发绑定的插件命令");

    await set({ snapshot: null, side: null, mode: "collapsed" });
    check(
      !document.querySelector(".plugin-surface-trail") &&
        !document.querySelector(".plugin-surface-side-row") &&
        stage().dataset.surfaceTinted !== "true",
      "快照清空或插件停用后行尾按钮、侧栏行与染色全部自动清理",
    );

    await set({ snapshot: FULL_SNAPSHOT, side: null, mode: "expanded", light: false, appearanceMode: "classic" });

    results.textContent = `${messages.join("\n")}\n\n全部 ${messages.length} 项检查通过。`;
    results.dataset.result = "passed";
  } catch (error) {
    results.textContent = `${messages.join("\n")}\nFAIL ${String(error)}`;
    results.dataset.result = "failed";
    console.error(error);
  }
}

await act(async () => {
  createRoot(document.getElementById("fixture")!).render(<StrictMode><Fixture /></StrictMode>);
});
if (automated) await runChecks();
else {
  Object.assign(globalThis, { IS_REACT_ACT_ENVIRONMENT: false });
  results.textContent = "演示：岛面常驻类贡献（行尾按钮、侧栏行、页角标、对比度染色）。加 ?test=1 运行检查。";
}
