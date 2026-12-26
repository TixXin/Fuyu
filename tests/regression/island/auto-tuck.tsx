import { act, StrictMode, useState } from "react";
import { createRoot } from "react-dom/client";
import { mockIPC } from "@tauri-apps/api/mocks";
import { emit } from "@tauri-apps/api/event";
import { islandContributions } from "../../../src/desktop/ui/features/plugin-kernel/useIslandContributions";
import { setCollapseHold } from "../../../src/desktop/ui/lib/island-collapse-hold/store";
import { DEFAULT_SETTINGS } from "../../../src/desktop/ui/lib/settings/settingsDefaults";
import {
  FOREGROUND_APP_CHANGED_EVENT,
  FOREGROUND_FULLSCREEN_CHANGED_EVENT,
  ISLAND_HOVER_CHANGED_EVENT,
  ISLAND_POSITION_CHANGED_EVENT,
  setIslandBannerRect,
  type ForegroundApp,
} from "../../../src/desktop/ui/windows/island/api";
import type { GameModeApp } from "../../../src/desktop/ui/lib/settings/gameModeApps";
import { startPanelEditing, stopPanelEditing } from "../../../src/desktop/ui/windows/island/custom-panels/panelEditing";
import { useGameMode } from "../../../src/desktop/ui/windows/island/useGameMode";
import { useIslandNavigation } from "../../../src/desktop/ui/windows/island/useIslandNavigation";
import { useIslandTucking } from "../../../src/desktop/ui/windows/island/useIslandTucking";
import { useTuckedHoverOpen } from "../../../src/desktop/ui/windows/island/useTuckedHoverOpen";
import { until } from "../shared/pollUntil";

const windowed: ForegroundApp = { process: "notes.exe", name: "Notes", onIslandMonitor: true, maximized: false, isBrowser: false };
const maximized: ForegroundApp = { ...windowed, maximized: true };
let inFront = windowed;
let answerLate: Promise<ForegroundApp> | null = null;

Object.assign(globalThis, { isTauri: true, IS_REACT_ACT_ENVIRONMENT: true });
mockIPC((command) => {
  if (command === "get_foreground_app") return answerLate ?? inFront;
  if (command === "get_foreground_fullscreen") return { active: false, onIslandMonitor: false };
  return null;
}, { shouldMockEvents: true });

const idleOff = { ...DEFAULT_SETTINGS, autoTuck: false };
const idleOn = { ...idleOff, autoTuck: true, autoTuckSeconds: 0.3 };
let island: ReturnType<typeof useIslandNavigation>;
let setEnabled: (value: boolean) => void;
let setDoNotDisturb: (value: boolean) => void;
let setOpensPanel: (value: boolean) => void;
let setSettings: (value: typeof idleOff) => void;
let setApps: (value: GameModeApp[]) => void;
let tuckings = 0;
let handsFocusBack = false;
let stripHidden = false;

function Harness() {
  const [enabled, changeEnabled] = useState(true);
  const [opensPanel, changeOpensPanel] = useState(false);
  const [settings, changeSettings] = useState(idleOff);
  const [doNotDisturb, changeDoNotDisturb] = useState(false);
  const [apps, changeApps] = useState<GameModeApp[]>([]);
  setApps = changeApps;
  setEnabled = changeEnabled;
  setDoNotDisturb = changeDoNotDisturb;
  setOpensPanel = changeOpensPanel;
  setSettings = changeSettings;
  const navigation = useIslandNavigation();
  island = navigation;
  const autoTucked = navigation.tuckSource === "auto";
  const game = useGameMode(
    { gameDoNotDisturb: doNotDisturb, gameAutoTuck: false, maximizedAutoTuck: enabled, gameModeApps: apps },
    {
      mode: navigation.mode,
      isTucked: navigation.isTucked,
      autoTucked,
      collapseIsland: navigation.collapseIsland,
      autoTuck: () => {
        tuckings += 1;
        navigation.autoTuck();
      },
      revealIsland: navigation.revealIsland,
    },
  );
  handsFocusBack = game.passthrough;
  stripHidden = game.hideTuckStrip;
  useIslandTucking({ settings, navigation });
  useTuckedHoverOpen({
    opensPanel,
    delayMs: 0,
    peekDelayMs: 0,
    isTucked: navigation.isTucked,
    isPeeking: navigation.isPeeking && navigation.mode === "collapsed",
    onPeek: navigation.peekIsland,
    onOpen: () => {
      navigation.openIslandPage("todo");
      navigation.markHoverOpen();
    },
    retractsAfterPeek: navigation.retractsAfterPeek,
    resumePeek: navigation.resumePeek,
  });
  return <p>mode {navigation.mode} · tucked {String(navigation.isTucked)}</p>;
}

createRoot(document.getElementById("fixture")!).render(<StrictMode><Harness /></StrictMode>);

const results = document.getElementById("results")!;
const messages: string[] = [];
const check = (condition: unknown, message: string) => {
  if (!condition) throw new Error(message);
  messages.push(`PASS ${message}`);
};
const wait = (ms: number) => act(async () => { await new Promise((resolve) => setTimeout(resolve, ms)); });
const send = (event: string, payload: unknown) => act(async () => { await emit(event, payload); });
const hover = (inside: boolean) => send(ISLAND_HOVER_CHANGED_EVENT, inside);
const foreground = async (next: ForegroundApp) => {
  inFront = next;
  await send(FOREGROUND_APP_CHANGED_EVENT, next);
};
const state = () => `${island.mode}/${island.isTucked ? "tucked" : "out"}`;
const settle = async (expected: string, message?: string) => {
  await until(() => state() === expected);
  if (state() !== expected) throw new Error(`${message ?? "准备步骤"}：应为 ${expected}，实际 ${state()}`);
  if (message) messages.push(`PASS ${message}`);
};
const touchLip = async () => {
  await hover(true);
  await settle("collapsed/out");
  await hover(false);
};

async function runChecks() {
  try {
    await until(() => Boolean(island));
    await wait(50);
    await foreground(maximized);
    await settle("collapsed/tucked", "前台窗口最大化后，岛自动贴边");

    await hover(true);
    await settle("collapsed/out");
    await wait(800);
    check(state() === "collapsed/out", "鼠标停在露出的岛上时不收回");
    await hover(false);
    await wait(250);
    check(state() === "collapsed/out", "鼠标刚移开时还不收回");
    await settle("collapsed/tucked", "鼠标移开后，岛重新贴边");

    await touchLip();
    await act(async () => { void setIslandBannerRect({ x: 0, y: 40, width: 200, height: 60 }); });
    await wait(1_000);
    check(state() === "collapsed/out", "有消息横幅时不收回");
    await act(async () => { void setIslandBannerRect(null); });
    await settle("collapsed/tucked", "消息横幅消失后收回");

    await act(async () => islandContributions.set("media", "playing", [{ kind: "hold", reason: "media.playing" }]));
    await touchLip();
    await settle("collapsed/tucked", "正在放音乐时照样收回");
    await touchLip();
    await act(async () => islandContributions.set("messages", "popup", [{ kind: "reveal", pauseIdle: true }]));
    await wait(1_000);
    check(state() === "collapsed/out", "岛上弹出提示时不收回");
    await act(async () => islandContributions.remove("messages", "popup"));
    await settle("collapsed/tucked", "提示消失后收回");

    await hover(true);
    await settle("collapsed/out");
    await act(async () => { window.dispatchEvent(new PointerEvent("pointerdown")); });
    await hover(false);
    await wait(900);
    check(state() === "collapsed/out", "正在拖动时不收回");
    await send(ISLAND_POSITION_CHANGED_EVENT, { x: 300, y: 0 });
    await settle("collapsed/tucked", "拖动放手后收回，不等一个可能收不到的松开事件");

    await foreground(windowed);
    await settle("collapsed/out", "露出又收回过，退出最大化后照样弹出来");

    await foreground(maximized);
    await settle("collapsed/tucked");
    await touchLip();
    await foreground(windowed);
    await wait(900);
    check(state() === "collapsed/out", "露出期间退出最大化，岛留在外面");

    await act(async () => setOpensPanel(true));
    await foreground(maximized);
    await settle("collapsed/tucked");
    await hover(true);
    await settle("expanded/out");
    await hover(false);
    await wait(900);
    check(state() === "expanded/out", "面板开着时不收回");
    await act(async () => island.collapseIsland());
    await settle("collapsed/tucked", "面板收起后重新贴边");
    await act(async () => setOpensPanel(false));

    await act(async () => island.revealIsland());
    await wait(900);
    check(state() === "collapsed/out", "用户自己叫出来的岛不收回");
    await act(async () => island.tuckIsland());
    await foreground(windowed);
    await wait(100);
    check(state() === "collapsed/tucked", "用户自己贴边的岛，退出最大化后仍贴着");
    await hover(true);
    await settle("collapsed/out");
    await hover(false);
    await wait(900);
    check(state() === "collapsed/out", "用户自己贴边的岛，露出后和以前一样留在外面");

    await foreground(maximized);
    await settle("collapsed/tucked");
    await act(async () => setEnabled(false));
    await settle("collapsed/out");
    inFront = windowed;
    tuckings = 0;
    await act(async () => setEnabled(true));
    await wait(100);
    check(tuckings === 0 && state() === "collapsed/out", "重新打开开关时不按关掉前的窗口贴边");

    await act(async () => {
      islandContributions.remove("media", "playing");
      island.openIslandPage("todo");
      setSettings({ ...idleOn, collapseMode: "manual" });
    });
    await wait(1_000);
    check(state() === "expanded/out", "只点按钮才收起时，展开着闲置也不贴边");
    await act(async () => setSettings({ ...idleOn, collapseMode: "outside" }));
    await settle("collapsed/tucked", "其他收起方式照旧，闲置后贴边");
    await act(async () => {
      island.openIslandPage("translation");
      setCollapseHold("fixture", "translation", true);
    });
    await wait(1_000);
    check(state() === "expanded/out", "页面有内容不收起时，闲置也不贴边");
    await act(async () => setCollapseHold("fixture", "translation", false));
    await settle("collapsed/tucked", "页面清空后，闲置照常贴边");
    await act(async () => {
      island.openIslandPage("todo");
      startPanelEditing("fuyu");
    });
    await wait(1_000);
    check(state() === "expanded/out", "正在编辑面板时不贴边");
    await act(async () => stopPanelEditing());
    await settle("collapsed/tucked", "编辑完再闲置，照常贴边");
    await act(async () => island.revealIsland());
    await act(async () => setSettings({ ...idleOn, collapseMode: "manual" }));
    await settle("collapsed/tucked", "收起着的岛闲置后照常贴边");
    await act(async () => {
      setSettings(idleOff);
      island.revealIsland();
    });
    await settle("collapsed/out");

    const fullscreen = (active: boolean, onIslandMonitor: boolean) => send(FOREGROUND_FULLSCREEN_CHANGED_EVENT, { active, onIslandMonitor });
    await act(async () => setDoNotDisturb(true));
    await wait(50);
    await act(async () => island.openIslandPage("todo"));
    await fullscreen(true, false);
    await wait(100);
    check(state() === "expanded/out", "另一块屏进全屏时，展开的岛不收起");
    await fullscreen(true, true);
    await settle("collapsed/out", "岛那块屏进全屏时，展开的岛收起");
    await act(async () => island.openIslandPage("todo"));
    await fullscreen(true, false);
    await wait(50);
    check(handsFocusBack, "全屏时又打开的岛，判断短暂变成不在这块屏，不会重新交还一次焦点");
    await fullscreen(true, true);
    await wait(100);
    check(state() === "expanded/out", "全屏时又打开的岛，判断变回来也不会再收一次");
    await fullscreen(false, false);
    await wait(50);
    check(!handsFocusBack, "退出全屏后恢复原样");
    await fullscreen(true, true);
    await settle("collapsed/out", "再次进全屏时，展开的岛照旧收起");
    await fullscreen(false, false);

    await act(async () => setDoNotDisturb(false));
    await foreground(windowed);
    await act(async () => setApps([{ process: "notes.exe", name: "Notes", action: "both" }]));
    await settle("collapsed/tucked", "名单里的软件没占满屏幕时贴边");
    check(!stripHidden && !handsFocusBack, "…露着边，鼠标碰得到");
    await touchLip();
    await settle("collapsed/tucked", "…碰一下滑出来，移开后贴回去");
    await foreground(maximized);
    await wait(50);
    check(stripHidden && handsFocusBack, "名单里的软件最大化时照旧完全藏起、点得穿");
    await foreground(windowed);
    await wait(50);
    check(state() === "collapsed/tucked" && !stripHidden && !handsFocusBack, "退出最大化后又能碰到");
    await act(async () => setApps([]));
    await settle("collapsed/out", "从名单移除后岛出来");

    await act(async () => setEnabled(false));
    let answer: (app: ForegroundApp) => void = () => undefined;
    answerLate = new Promise((resolve) => { answer = resolve; });
    await act(async () => setEnabled(true));
    await foreground(maximized);
    await settle("collapsed/tucked");
    await act(async () => answer(windowed));
    await wait(100);
    check(state() === "collapsed/tucked", "晚到的旧回答不会盖掉刚收到的前台窗口");
    answerLate = null;
    await foreground(windowed);
    await settle("collapsed/out");

    results.textContent = `${messages.join("\n")}\n\n全部 ${messages.length} 项检查通过。`;
    results.dataset.result = "passed";
  } catch (error) {
    results.textContent = `${messages.join("\n")}\nFAIL ${String(error)}`;
    results.dataset.result = "failed";
  }
}

void runChecks();
