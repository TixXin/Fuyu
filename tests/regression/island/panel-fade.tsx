import { act, StrictMode } from "react";
import { createRoot } from "react-dom/client";
import { mockIPC } from "@tauri-apps/api/mocks";
import "../../../src/desktop/ui/styles/tokens.css";
import "../../../src/desktop/ui/styles/fonts.css";
import "../../../src/desktop/ui/styles/base.css";
import "../../../src/desktop/ui/windows/island/IslandApp.css";
import "../../../src/desktop/ui/windows/island/IslandTopEdge.css";
import "../../../src/desktop/ui/windows/island/custom-panels/CustomPanelPage.css";
import { I18nProvider } from "../../../src/desktop/ui/i18n";
import { DEFAULT_SETTINGS, normalizeSettings } from "../../../src/desktop/ui/lib/settings/settings";
import { PANEL_FADE_PRESET_VALUES } from "../../../src/desktop/ui/lib/settings/panelFadeSettings";
import type { IslandSettings } from "../../../src/desktop/ui/lib/settings/types";
import { withBuiltinTheme } from "../../../src/desktop/ui/lib/theme/builtinThemes";
import { resolveThemeColors } from "../../../src/desktop/ui/lib/theme/themeMode";
import type { IslandEdge } from "../../../src/desktop/ui/windows/island/api";
import { IslandShell } from "../../../src/desktop/ui/windows/island/IslandShell";
import { getIslandStageStyle } from "../../../src/desktop/ui/windows/island/stageStyle";
import { useIslandGlass } from "../../../src/desktop/ui/windows/island/useIslandGlass";
import { isLightIsland } from "../../../src/desktop/ui/utils/color";
import { until } from "../shared/pollUntil";

Object.assign(globalThis, { isTauri: true, IS_REACT_ACT_ENVIRONMENT: true });

mockIPC((command) => {
  if (command === "list_plugin_views") return { views: [], status: [] };
  if (command === "get_qq_mail_state") return [];
  return null;
}, { shouldMockEvents: true });

const FEATURES = {
  todo: true, music: false, clipboard: true, shelf: false,
  qq: false, wechat: false, qqMail: false, agents: true,
  translation: false, calendar: false, screenshots: false, timer: false,
};

type FadeCase = {
  id: string;
  label: string;
  edge: IslandEdge;
  settings: IslandSettings;
};

function themed(id: "midnightIndigo" | "liquidAurora", dark: boolean, patch: Partial<IslandSettings>): IslandSettings {
  return resolveThemeColors({
    ...withBuiltinTheme(DEFAULT_SETTINGS, id),
    themeMode: dark ? "dark" : "light",
    panelDark: false,
    ...patch,
  }, dark);
}

const CASES: FadeCase[] = [
  {
    id: "dark-top",
    label: "午夜靛蓝 · 深色 · 贴顶（向下渐隐）",
    edge: "top",
    settings: themed("midnightIndigo", true, { panelFade: true, ...PANEL_FADE_PRESET_VALUES.medium, panelFadeDirection: "auto" }),
  },
  {
    id: "light-top",
    label: "午夜靛蓝 · 浅色 · 贴顶（向下渐隐）",
    edge: "top",
    settings: themed("midnightIndigo", false, { panelFade: true, ...PANEL_FADE_PRESET_VALUES.airy, panelFadeDirection: "auto" }),
  },
  {
    id: "dark-bottom",
    label: "午夜靛蓝 · 深色 · 贴底（向上渐隐）",
    edge: "bottom",
    settings: themed("midnightIndigo", true, { panelFade: true, ...PANEL_FADE_PRESET_VALUES.medium, panelFadeDirection: "auto" }),
  },
  {
    id: "light-bottom",
    label: "午夜靛蓝 · 浅色 · 贴底（向上渐隐）",
    edge: "bottom",
    settings: themed("midnightIndigo", false, { panelFade: true, ...PANEL_FADE_PRESET_VALUES.subtle, panelFadeDirection: "auto" }),
  },
  {
    id: "glass-top",
    label: "流彩极光 · 液态玻璃 · 贴顶（保留模糊）",
    edge: "top",
    settings: themed("liquidAurora", true, {
      panelFade: true,
      ...PANEL_FADE_PRESET_VALUES.airy,
      panelFadeDirection: "auto",
      glassBackdrop: "none",
    }),
  },
];

function CaseCard({ item }: { item: FadeCase }) {
  const isLight = isLightIsland(item.settings.islandBackgroundColor);
  const isGlass = item.settings.appearanceMode === "liquidGlass";
  const { glass, glassStyle } = useIslandGlass({
    settings: item.settings,
    background: item.settings.islandBackgroundColor,
    accent: item.settings.accentColor,
    cover: null,
    mode: "expanded",
    isTucked: false,
    quiet: false,
    reducedMotion: true,
  });
  const stageStyle = {
    ...getIslandStageStyle(item.settings, "expanded", 220, 196, 320, item.settings.accentColor, 1, item.edge),
    ...(isGlass ? glassStyle : {}),
  };

  return (
    <div className="fade-case" data-case={item.id}>
      <div className="fade-case__label">{item.label}</div>
      <div
        className={`fade-stage${isLight ? " island-light" : ""}${item.edge === "bottom" ? " fade-stage--bottom" : ""}`}
        style={stageStyle}
      >
        <IslandShell
          mode="expanded"
          page="todo"
          isTucked={false}
          isDetached={true}
          showTitle={false}
          showCollapsedText={true}
          appearanceMode={item.settings.appearanceMode}
          nativeGlassState={isGlass ? "css-fallback" : "disabled"}
          glass={isGlass ? { ...glass, nativeState: "css-fallback" } : undefined}
          features={FEATURES}
          showCollapseButton={true}
          onOpenPage={() => {}}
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
          <div className="fade-content">
            <strong>{item.label}</strong>
            <span className="fade-content__sub">面板渐隐：靠近贴边实心，往外平滑透明</span>
            <div className="custom-panel fade-cards">
              <div className="custom-panel__cell">电池 100%</div>
              <div className="custom-panel__cell">网速 12 KB/s</div>
            </div>
          </div>
        </IslandShell>
      </div>
    </div>
  );
}

const automated = new URLSearchParams(location.search).has("test");
await act(async () => {
  createRoot(document.getElementById("fixture")!).render(
    <StrictMode>
      <I18nProvider>
        {CASES.map((item) => <CaseCard key={item.id} item={item} />)}
      </I18nProvider>
    </StrictMode>,
  );
});

const results = document.getElementById("results")!;
const messages: string[] = [];
const check = (condition: unknown, label: string) => {
  if (!condition) throw new Error(label);
  messages.push(`PASS ${label}`);
};

function isDownward(gradient: string) {
  return gradient.includes("to bottom") || gradient.includes("180deg") || /linear-gradient\(\s*rgba?\(/.test(gradient);
}

function isUpward(gradient: string) {
  return gradient.includes("to top") || gradient.includes("0deg");
}

async function runChecks() {
  try {
    await until(() => document.querySelectorAll(".fade-case .island").length === CASES.length, 4000);
    check(!document.documentElement.hasAttribute("data-skin"), "标准风格下根元素不挂 data-skin");

    for (const id of ["dark-top", "light-top", "dark-bottom", "light-bottom"] as const) {
      const stage = document.querySelector<HTMLElement>(`[data-case="${id}"] .fade-stage`)!;
      const island = stage.querySelector<HTMLElement>(".island")!;
      const fadeVar = stage.style.getPropertyValue("--island-panel-fade");
      const bgImage = getComputedStyle(island).backgroundImage;
      const expectUp = id.endsWith("bottom");
      check(
        fadeVar.startsWith("linear-gradient(") && bgImage.includes("linear-gradient("),
        `${id} 的展开面板应用了渐变背景（${fadeVar.slice(0, 32)}…）`,
      );
      check(
        expectUp ? isUpward(fadeVar) && isUpward(bgImage) : isDownward(fadeVar) && isDownward(bgImage),
        `${id} 的渐隐方向为 ${expectUp ? "向上（贴底反向）" : "向下（贴顶正向）"}`,
      );
    }

    const alpha = (color: string) => {
      const parts = (/rgba?\(([^)]+)\)/.exec(color)?.[1] ?? "0, 0, 0, 0").split(",").map(Number);
      return parts.length > 3 ? parts[3] : 1;
    };
    for (const item of CASES) {
      const cards = Array.from(document.querySelectorAll<HTMLElement>(`[data-case="${item.id}"] .custom-panel__cell`));
      const fills = cards.map((card) => getComputedStyle(card).backgroundColor);
      check(
        cards.length === 2 && fills.every((fill) => Math.abs(alpha(fill) - item.settings.opacity / 100) < 0.01),
        `${item.id} 开了面板渐隐时首页卡片垫着面板实心端的底色（${fills.join(" / ")}），面板下半截变透也不透出后面的窗口`,
      );
    }

    const glassStage = document.querySelector<HTMLElement>('[data-case="glass-top"] .fade-stage')!;
    const glassIsland = glassStage.querySelector<HTMLElement>(".island")!;
    const glassBg = getComputedStyle(glassIsland).backgroundImage;
    const glassLayer = glassIsland.querySelector<HTMLElement>(".island__glass")!;
    check(
      glassBg.includes("linear-gradient(") && getComputedStyle(glassLayer).display !== "none",
      "液态玻璃模式下渐隐作用于着色层，同时保留玻璃图层",
    );

    const liveProbe = document.createElement("div");
    liveProbe.className = "fade-stage";
    liveProbe.style.cssText = glassStage.style.cssText;
    liveProbe.innerHTML = '<div class="island island--appearance-liquidGlass island--expanded" data-glass-live style="position: relative; top: 0; left: 0; width: 320px; height: 196px"><div class="island__glass"><span class="island__glass-live" style="--glass-live-x: -24px; --glass-live-y: -6px; --glass-live-width: 368px; --glass-live-height: 120px"><canvas></canvas></span></div></div>';
    document.body.append(liveProbe);
    try {
      const liveTint = getComputedStyle(liveProbe.querySelector(".island__glass-live")!, "::after");
      const tintBox = [liveTint.left, liveTint.top, liveTint.width, liveTint.height].join(" ");
      check(
        tintBox === "24px 6px 320px 196px" && liveTint.backgroundImage.includes("linear-gradient("),
        `实时模糊的着色层按面板铺满（${tintBox}），截图还没跟上面板变高时渐隐也不错位、不漏出未模糊的桌面`,
      );
    } finally {
      liveProbe.remove();
    }

    const legacyOnyx = normalizeSettings({ uiSkin: "onyx" });
    check(
      legacyOnyx.panelFade === true && legacyOnyx.panelFadeTint === "custom" && legacyOnyx.panelFadeTintColor === "#181b23" && legacyOnyx.panelFadeTintColorLight === "#f5f8ff",
      "曜石旧数据缺少 panelFade 字段时自动补齐曜石渐隐参数",
    );

    const offStyle = getIslandStageStyle(DEFAULT_SETTINGS, "expanded", 220, 196, 320, null, 1, "top") as Record<string, unknown>;
    check(!("--island-panel-fade" in offStyle) && !("--island-panel-solid" in offStyle), "默认关闭时不输出 --island-panel-fade、--island-panel-solid 变量");

    results.textContent = `${messages.join("\n")}\n\n全部 ${messages.length} 项检查通过。`;
    document.documentElement.dataset.testResult = "passed";
  } catch (error) {
    results.textContent = `${messages.join("\n")}\nFAIL ${String(error)}`;
    document.documentElement.dataset.testResult = "failed";
    console.error(error);
  }
}

if (automated) await runChecks();
else {
  Object.assign(globalThis, { IS_REACT_ACT_ENVIRONMENT: false });
  results.textContent = "演示：标准风格 + 非曜石内置主题下的面板渐隐（深 / 浅、贴顶 / 贴底、液态玻璃）。加 ?test=1 运行检查。";
}
