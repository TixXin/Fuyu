import { act, StrictMode, useEffect, useMemo, useState, type CSSProperties } from "react";
import { createRoot } from "react-dom/client";
import { emit } from "@tauri-apps/api/event";
import { mockIPC } from "@tauri-apps/api/mocks";
import "../../../src/desktop/ui/styles/tokens.css";
import "../../../src/desktop/ui/styles/fonts.css";
import "../../../src/desktop/ui/styles/base.css";
import "../../../src/desktop/ui/windows/island/IslandApp.css";
import { I18nProvider, LOCALE_STORAGE_KEY, TRANSLATIONS, useLocale } from "../../../src/desktop/ui/i18n";
import { IslandShell } from "../../../src/desktop/ui/windows/island/IslandShell";
import { FirstHintActions, FirstHintNotice } from "../../../src/desktop/ui/windows/island/first-hints/FirstHintNotice";
import { FIRST_HINTS } from "../../../src/desktop/ui/windows/island/first-hints/catalog";
import type { FirstHintId, HintAction } from "../../../src/desktop/ui/windows/island/first-hints/hints";
import { FIRST_HINTS_STORAGE_KEY } from "../../../src/desktop/ui/windows/island/first-hints/storage";
import { useFirstHints, type FirstHintsController } from "../../../src/desktop/ui/windows/island/first-hints/useFirstHints";
import { collapsedWidth } from "../../../src/desktop/ui/windows/island/collapsedWidth";
import { shouldDeferForActionZone } from "../../../src/desktop/ui/windows/island/hoverActionZone";
import { useHoverExpand } from "../../../src/desktop/ui/windows/island/useHoverExpand";
import { applyIslandNotch, notchFittedWidth } from "../../../src/desktop/ui/windows/island/notch";
import { ISLAND_HOVER_CHANGED_EVENT, type IslandNotch } from "../../../src/desktop/ui/windows/island/api";
import { PluginNotificationActions } from "../../../src/desktop/ui/features/messages/island/PluginNotificationActions";
import { applyDocumentSkin } from "../../../src/desktop/ui/lib/theme/useWindowSkin";

type Locale = keyof typeof TRANSLATIONS;
type SkinId = Parameters<typeof applyDocumentSkin>[0];
import { requestSettingsFocus, takeFocusRequest } from "../../../src/desktop/ui/windows/settings/storage";
import "../../../src/desktop/ui/windows/settings/slots/categories";
import { settingsCategoryFor } from "../../../src/desktop/ui/windows/settings/categories";
import { animationsDone, until } from "../shared/pollUntil";

Object.assign(globalThis, { isTauri: true, IS_REACT_ACT_ENVIRONMENT: true });
const automated = new URLSearchParams(location.search).has("test");
const prevLocale = localStorage.getItem(LOCALE_STORAGE_KEY);
const prevHints = localStorage.getItem(FIRST_HINTS_STORAGE_KEY);
localStorage.setItem(LOCALE_STORAGE_KEY, "zh-CN");
localStorage.removeItem(FIRST_HINTS_STORAGE_KEY);
window.addEventListener("beforeunload", () => {
  if (prevLocale === null) localStorage.removeItem(LOCALE_STORAGE_KEY);
  else localStorage.setItem(LOCALE_STORAGE_KEY, prevLocale);
  if (prevHints === null) localStorage.removeItem(FIRST_HINTS_STORAGE_KEY);
  else localStorage.setItem(FIRST_HINTS_STORAGE_KEY, prevHints);
});

mockIPC((command) => {
  if (command === "list_plugin_views") return { views: [], status: [] };
  if (command === "get_qq_mail_state") return [];
  return null;
}, { shouldMockEvents: true });

type TrackedTimer = { id: number; fn: () => void; cleared: boolean };
const hintTimers: TrackedTimer[] = [];
const realSetTimeout = window.setTimeout.bind(window);
const realClearTimeout = window.clearTimeout.bind(window);
let nextFakeTimerId = 900_000;
window.setTimeout = ((handler: TimerHandler, timeout?: number, ...args: unknown[]) => {
  if (timeout === 8000 && typeof handler === "function") {
    const entry: TrackedTimer = { id: ++nextFakeTimerId, fn: () => handler(...args), cleared: false };
    hintTimers.push(entry);
    return entry.id;
  }
  return realSetTimeout(handler, timeout, ...args);
}) as typeof window.setTimeout;
window.clearTimeout = ((id?: number) => {
  const found = hintTimers.find((entry) => entry.id === id);
  if (found) {
    found.cleared = true;
    return;
  }
  realClearTimeout(id);
}) as typeof window.clearTimeout;

type State = { hintId: FirstHintId; skin: SkinId; notch: IslandNotch | null; liveMode: boolean; liveCanShow: boolean; mode: "collapsed" | "expanded"; hoverExpand: boolean; hideNotice: boolean; pluginNotice: boolean };

let change: (next: Partial<State>) => void;
let changeLocale: (next: Locale) => void;
let currentMode: "collapsed" | "expanded" = "collapsed";
const triggeredActions: HintAction[] = [];
const pluginActionsClicked: string[] = [];
let dismissedCount = 0;

function FixtureInner() {
  const { locale, setLocale } = useLocale();
  changeLocale = setLocale;
  const [state, setState] = useState<State>({ hintId: "quietMode", skin: "default", notch: null, liveMode: false, liveCanShow: false, mode: "collapsed", hoverExpand: false, hideNotice: false, pluginNotice: false });
  currentMode = state.mode;
  change = (next) => setState((current) => ({ ...current, ...next }));

  useHoverExpand({
    expandOnHover: state.hoverExpand, collapseOnLeave: false, delayMs: 0, paused: false, collapseDelayMs: 120, mode: state.mode, isTucked: false,
    onExpand: () => setState((current) => ({ ...current, mode: "expanded" })),
    onCollapse: () => setState((current) => ({ ...current, mode: "collapsed" })),
  });

  useEffect(() => {
    applyDocumentSkin(state.skin);
  }, [state.skin]);

  useEffect(() => {
    applyIslandNotch(state.notch);
    return () => applyIslandNotch(null);
  }, [state.notch]);

  const liveHints = useFirstHints(
    { signals: [], opened: state.mode === "expanded", context: { pageSwipe: true, islandExpandShortcut: "" } },
    { canShow: state.liveMode && state.liveCanShow && state.mode === "collapsed", paused: !state.liveMode },
  );

  const spec = FIRST_HINTS.find((item) => item.id === state.hintId) ?? FIRST_HINTS[0];
  const staticController = useMemo<FirstHintsController>(() => ({
    current: spec,
    dismiss: () => { dismissedCount += 1; },
    turnOff: () => {},
    hold: () => {},
    release: () => {},
  }), [spec]);

  const activeHints = state.liveMode ? liveHints : staticController;
  const activeSpec = activeHints.current;
  const tipText = activeSpec ? TRANSLATIONS[locale].island.firstHint.tips[activeSpec.id] : null;
  const baseWidth = collapsedWidth({
    lines: [],
    noticeText: tipText,
    appName: TRANSLATIONS[locale].island.appName,
    showTitle: false,
    widthExtra: 0,
    peeking: false,
    center: false,
    centerWidth: 0,
    sideWidth: 0,
    viewportWidth: 1280,
    devicePixelRatio: 1,
  });
  const width = notchFittedWidth(baseWidth, state.notch, 1);

  const notice = useMemo(() => {
    if (state.hideNotice) return null;
    if (state.pluginNotice) {
      return {
        content: <span className="island-message-preview__body">新插件通知内容</span>,
        actions: <PluginNotificationActions actions={[{ id: "open", title: "查看" }]} onAction={(id) => { pluginActionsClicked.push(id); }} />,
      };
    }
    return activeSpec ? ({
      content: <FirstHintNotice key={activeSpec.id} hints={activeHints} />,
      actions: <FirstHintActions hints={activeHints} onAction={(action) => { triggeredActions.push(action); }} />,
    }) : null;
  }, [activeHints, activeSpec, state.hideNotice, state.pluginNotice]);

  return (
    <div
      className="stage"
      style={{
        "--collapsed-island-width": `${width}px`,
        "--island-scale": 1,
        "--island-collapsed-scale": 1,
        "--island-expanded-scale": 1,
        "--expanded-island-width": "560px",
        "--expanded-island-height": "306px",
        "--island-top-fillet-size": 8,
      } as CSSProperties}
    >
      <IslandShell
        mode={state.mode}
        page="todo"
        isTucked={false}
        isDetached={false}
        showTitle={false}
        showCollapsedText={true}
        appearanceMode="classic"
        nativeGlassState="disabled"
        features={{ todo: true, music: false, clipboard: false, shelf: false, qq: false, wechat: false, qqMail: false, agents: false, translation: false, calendar: false, screenshots: false, timer: false }}
        notice={notice}
        onOpenPage={() => {}}
        onPageChange={() => {}}
        onWindowDragStart={() => {}}
        onCollapse={() => {}}
        onResetPosition={() => {}}
        minimizesToTray
        onMinimize={() => {}}
        onOpenSettings={() => {}}
        onOpenTranslator={() => {}}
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

function Fixture() {
  return <I18nProvider><FixtureInner /></I18nProvider>;
}

const messages: string[] = [];
function check(condition: unknown, label: string) {
  if (!condition) throw new Error(label);
  messages.push(`PASS ${label}`);
}

const set = (next: Partial<State>) => act(async () => { change(next); });
const setLocale = (next: Locale) => act(async () => { changeLocale(next); });
const results = document.getElementById("results")!;
const ALL_HINT_IDS: readonly FirstHintId[] = ["collapsedMenu", "pageSwipe", "expandShortcut", "quietMode", "agent", "message", "tuck"];
const MAC_NOTCH: IslandNotch = { width: 180, height: 32, simulated: false };

async function waitStable() {
  await until(() => {
    const island = document.querySelector<HTMLElement>(".island");
    const hint = document.querySelector<HTMLElement>(".first-hint");
    return Boolean(island && hint && animationsDone(island) && animationsDone(hint));
  }, 2000);
}

async function checkNoTruncation(locale: Locale, skin: SkinId, notch: IslandNotch | null, tag: string) {
  await setLocale(locale);
  await set({ skin, notch, liveMode: false });
  for (const id of ALL_HINT_IDS) {
    await set({ hintId: id });
    await waitStable();
    const textEl = document.querySelector<HTMLElement>(".first-hint__text");
    check(Boolean(textEl), `${tag}/${locale}/${id} 正文已渲染`);
    const overflow = (textEl?.scrollWidth ?? 0) - (textEl?.clientWidth ?? 0);
    check(overflow <= 1, `${tag}/${locale}/${id} 默认宽度下不截断 (scroll=${textEl?.scrollWidth}, client=${textEl?.clientWidth})`);
  }
}

async function runChecks() {
  try {
    await document.fonts?.ready;
    await checkNoTruncation("en", "default", null, "default");
    await checkNoTruncation("zh-CN", "default", null, "default");
    await checkNoTruncation("en", "onyx", null, "onyx");
    await checkNoTruncation("zh-CN", "onyx", null, "onyx");
    await checkNoTruncation("en", "default", MAC_NOTCH, "notch");
    await checkNoTruncation("zh-CN", "default", MAC_NOTCH, "notch");

    await setLocale("en");
    await set({ skin: "default", notch: null, liveMode: false, hintId: "quietMode" });
    await waitStable();
    const quietEn = document.querySelector<HTMLElement>(".first-hint__text")?.textContent?.toLowerCase() ?? "";
    check(quietEn.includes("game") && (quietEn.includes("full screen") || quietEn.includes("fullscreen")), "英文 quietMode 包含游戏与全屏关键词");

    triggeredActions.length = 0;
    dismissedCount = 0;
    await act(async () => {
      document.querySelector<HTMLButtonElement>("[data-hint-action='settings']")?.click();
    });
    const quietAction = triggeredActions[triggeredActions.length - 1];
    check(quietAction?.kind === "settings" && quietAction.section === "behaviorPower" && dismissedCount === 1, "quietMode 跳转按钮指向全屏与省电页签 behaviorPower");
    if (quietAction?.kind === "settings") {
      requestSettingsFocus(quietAction.section);
      const taken = takeFocusRequest();
      check(taken?.section === "behaviorPower" && settingsCategoryFor(taken.section) === "behaviorPower", "设置窗口聚焦请求准确落在 behaviorPower");
    }

    await set({ hintId: "expandShortcut" });
    await waitStable();
    triggeredActions.length = 0;
    await act(async () => {
      document.querySelector<HTMLButtonElement>("[data-hint-action='settings']")?.click();
    });
    const shortcutAction = triggeredActions[triggeredActions.length - 1];
    check(shortcutAction?.kind === "settings" && shortcutAction.section === "shortcuts", "expandShortcut 跳转按钮保持指向 shortcuts");

    hintTimers.length = 0;
    localStorage.setItem(FIRST_HINTS_STORAGE_KEY, JSON.stringify({ dismissed: ["collapsedMenu", "pageSwipe", "expandShortcut"], shown: {}, lastShownAt: 0, opens: 40, off: false }));
    await set({ liveMode: true, liveCanShow: true });
    await waitStable();

    const hintEl = document.querySelector<HTMLElement>(".first-hint")!;
    const textEl = document.querySelector<HTMLElement>(".first-hint__text")!;
    const actionsEl = document.querySelector<HTMLElement>(".first-hint__actions")!;
    check(hintEl.dataset.firstHint === "quietMode", "真实 useFirstHints 按展开次数展示 quietMode 小贴士");
    check(hintTimers.filter((entry) => !entry.cleared).length === 1, "提示出现后启动 8 秒自动消失计时");
    check(getComputedStyle(hintEl).pointerEvents === "auto", "提示正文允许接收指针事件");
    check(hintEl.dataset.hoverZone === "actions" && actionsEl.dataset.hoverZone === "actions", "提示正文与按钮均标记为不触发悬停展开区域");

    const textBox = textEl.getBoundingClientRect();
    const cx = textBox.left + textBox.width / 2;
    const cy = textBox.top + textBox.height / 2;
    const hit = document.elementFromPoint(cx, cy);
    check(Boolean(hit && hintEl.contains(hit)), "正文中心坐标命中提示节点而非被 pointer-events: none 穿透");

    const now = Date.now();
    check(
      shouldDeferForActionZone(document, { prev: null, curr: { x: cx, y: cy, at: now } }, now) === true,
      "默认悬停展开模式下指针停在提示正文上不触发自动展开",
    );
    const actionsBox = actionsEl.getBoundingClientRect();
    check(
      shouldDeferForActionZone(document, { prev: null, curr: { x: actionsBox.left + actionsBox.width / 2, y: actionsBox.top + actionsBox.height / 2, at: now } }, now) === true,
      "默认悬停展开模式下指针停在提示按钮上不触发自动展开",
    );

    await act(async () => {
      hintEl.dispatchEvent(new PointerEvent("pointerover", { bubbles: true, clientX: cx, clientY: cy }));
      hintEl.dispatchEvent(new PointerEvent("pointerenter", { bubbles: false, clientX: cx, clientY: cy }));
    });
    check(hintTimers.filter((entry) => !entry.cleared).length === 0 && Boolean(document.querySelector(".first-hint")), "指针悬停正文时暂停 8 秒计时且提示不消失");

    await act(async () => {
      hintEl.dispatchEvent(new PointerEvent("pointerout", { bubbles: true, clientX: 0, clientY: 0 }));
      hintEl.dispatchEvent(new PointerEvent("pointerleave", { bubbles: false, clientX: 0, clientY: 0 }));
    });
    const resumed = hintTimers.filter((entry) => !entry.cleared);
    check(resumed.length === 1, "指针移开正文后重新起 8 秒倒计时");
    await act(async () => {
      resumed[0].fn();
    });
    check(!document.querySelector(".first-hint"), "移开后满 8 秒提示消失");

    const waitMs = (ms: number) => act(async () => { await new Promise((resolve) => realSetTimeout(resolve, ms)); });
    const movePointer = (x: number, y: number) => act(async () => { window.dispatchEvent(new PointerEvent("pointermove", { bubbles: true, clientX: x, clientY: y })); });
    const emitHover = (inside: boolean) => act(async () => { await emit(ISLAND_HOVER_CHANGED_EVENT, inside); });
    const sweep = async (points: [number, number][], stepMs: number) => {
      for (let i = 0; i < points.length; i += 1) {
        await movePointer(points[i][0], points[i][1]);
        if (i + 1 < points.length) await waitMs(stepMs);
      }
    };

    await set({ liveMode: false, mode: "collapsed", hoverExpand: true, hideNotice: false, pluginNotice: false, hintId: "quietMode" });
    await waitStable();
    const barBox = document.querySelector<HTMLElement>(".island__collapsed")!.getBoundingClientRect();
    const quietBox = document.querySelector<HTMLElement>(".first-hint")!.getBoundingClientRect();
    const settingsBtn = document.querySelector<HTMLButtonElement>("[data-hint-action='settings']")!;
    const settingsBox = settingsBtn.getBoundingClientRect();
    const barMidY = barBox.top + barBox.height / 2;

    await emitHover(true);
    await waitMs(40);
    check(currentMode === "collapsed" && Boolean(document.querySelector(".first-hint")), "默认延时 0ms 下刚碰收起条下缘不立即展开");
    await sweep([[quietBox.left + quietBox.width / 2, barBox.bottom - 1], [quietBox.left + quietBox.width / 2, quietBox.top + quietBox.height / 2]], 40);
    await waitMs(280);
    check(currentMode === "collapsed" && Boolean(document.querySelector(".first-hint")), "默认延时 0ms 下从下方移向小贴士正文岛不展开");
    await emitHover(false);

    triggeredActions.length = 0;
    await emitHover(true);
    await sweep([[barBox.left + 4, barMidY], [barBox.left + 48, barMidY], [settingsBox.left + settingsBox.width / 2, settingsBox.top + settingsBox.height / 2]], 60);
    await waitMs(260);
    check(currentMode === "collapsed" && Boolean(document.querySelector(".first-hint")), "默认延时 0ms 下从左侧移向小贴士箭头岛不展开");
    await act(async () => { settingsBtn.click(); });
    check(triggeredActions[triggeredActions.length - 1]?.kind === "settings", "默认延时 0ms 下能点到小贴士箭头按钮");
    await emitHover(false);

    pluginActionsClicked.length = 0;
    await set({ pluginNotice: true, mode: "collapsed" });
    const pluginBtn = document.querySelector<HTMLButtonElement>(".plugin-notification-action")!;
    const pluginBox = pluginBtn.getBoundingClientRect();
    await emitHover(true);
    await sweep([[barBox.left + 12, barMidY], [barBox.left + 72, barMidY], [pluginBox.left + pluginBox.width / 2, pluginBox.top + pluginBox.height / 2]], 70);
    await waitMs(260);
    check(currentMode === "collapsed", "默认延时 0ms 下从左侧移向插件通知按钮岛不展开");
    await act(async () => { pluginBtn.click(); });
    check(pluginActionsClicked.includes("open"), "默认延时 0ms 下能点到插件通知按钮");
    await emitHover(false);

    await set({ pluginNotice: false, hideNotice: true, mode: "collapsed" });
    await emitHover(true);
    await waitMs(80);
    check(currentMode === "expanded", "无提示时默认延时 0ms 悬停展开仍立即触发");
    await emitHover(false);

    await setLocale("zh-CN");
    await set({ skin: "default", notch: null, liveMode: false, mode: "collapsed", hoverExpand: false, hideNotice: false, pluginNotice: false, hintId: "quietMode" });
    await waitStable();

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
  results.textContent = "演示：岛上小贴士。加 ?test=1 运行检查。";
}
