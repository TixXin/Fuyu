import { act, StrictMode } from "react";
import { createRoot } from "react-dom/client";
import { mockIPC } from "@tauri-apps/api/mocks";
import { emit } from "@tauri-apps/api/event";
import { DEFAULT_SETTINGS } from "../../../src/desktop/ui/lib/settings/settingsDefaults";
import { STORAGE_KEY, loadSettings } from "../../../src/desktop/ui/lib/settings/storage";
import { useIslandSettings } from "../../../src/desktop/ui/lib/settings/useIslandSettings";
import type { IslandSettings } from "../../../src/desktop/ui/lib/settings/types";
import { ISLAND_NOTCH_CHANGED_EVENT, type IslandLayout } from "../../../src/desktop/ui/windows/island/api";
import { notchFittedWidth, trackIslandNotch, useIslandNotch } from "../../../src/desktop/ui/windows/island/notch";
import { ISLAND_POSITION_STORAGE_KEY } from "../../../src/desktop/ui/windows/island/storage";
import { useIslandWindow } from "../../../src/desktop/ui/windows/island/useIslandWindow";
import { ISLAND_POSITION_RESET_STORAGE_KEY, requestIslandPositionReset, requestNotchRecenter } from "../../../src/desktop/ui/windows/settings/storage";
import { until } from "../shared/pollUntil";

const QUIET_MS = 700;
const DRAGGED = { x: 420, y: 60 };
const BAR_WIDTH = 240;

type Native = {
  marginY: number;
  collapsedScale: number;
  fitNotch: boolean;
  underMenuBar: boolean;
  autoForm: boolean;
  tuckStyle: string;
  tuckLipHeight: number;
  tuckLipWidth: number;
  dragGrid: boolean;
  monitorFollow: string;
  customPosition: unknown;
  hydrated: boolean;
  notch: boolean;
};

const native = { marginY: 0, collapsedScale: 1, fitNotch: false, underMenuBar: false, autoForm: false, customPosition: null, hydrated: false, notch: false } as Native;
const calls: string[] = [];
const failing = new Set<string>();

function place() {
  const notch = native.fitNotch && !native.underMenuBar && native.marginY <= 0 && native.customPosition === null;
  if (notch === native.notch) return;
  native.notch = notch;
  void emit(ISLAND_NOTCH_CHANGED_EVENT, notch ? { width: 72, height: 32, simulated: true } : null);
}

localStorage.clear();
localStorage.setItem(ISLAND_POSITION_STORAGE_KEY, JSON.stringify(DRAGGED));
localStorage.setItem(STORAGE_KEY, JSON.stringify({ ...DEFAULT_SETTINGS, islandForm: "pill" }));
Object.assign(globalThis, { isTauri: true, IS_REACT_ACT_ENVIRONMENT: true });
mockIPC((command, payload) => {
  calls.push(command);
  if (failing.delete(command)) throw new Error(`${command} failed`);
  const args = (payload ?? {}) as Record<string, unknown>;
  if (command === "set_island_layout") {
    const { marginY, collapsedScale, fitNotch, underMenuBar, autoForm, tuckStyle, tuckLipHeight, tuckLipWidth, dragGrid } = args.layout as Native & IslandLayout;
    Object.assign(native, { marginY, collapsedScale, fitNotch, underMenuBar, autoForm, tuckStyle, tuckLipHeight, tuckLipWidth, dragGrid });
    place();
  }
  if (command === "set_island_interaction") {
    const { marginY, collapsedScale, tuckStyle, tuckLipHeight, tuckLipWidth, monitorFollow, customPosition } = args as unknown as Native;
    Object.assign(native, { marginY, collapsedScale, tuckStyle, tuckLipHeight, tuckLipWidth, monitorFollow });
    if (!native.hydrated) native.customPosition = customPosition;
    native.hydrated = true;
    place();
    return "disabled";
  }
  if (command === "reset_island_position") {
    native.customPosition = null;
    place();
  }
  return null;
}, { shouldMockEvents: true });

function Island() {
  const [current, setSettings, reloadSettings] = useIslandSettings();
  const notch = useIslandNotch();
  useIslandWindow({
    mode: "collapsed",
    isTucked: false,
    settings: current,
    setSettings,
    reloadSettings,
    expandedIslandHeight: 300,
    expandedIslandWidth: 400,
    collapsedIslandWidth: notchFittedWidth(BAR_WIDTH, notch, current.collapsedScale),
    ready: true,
    onCollapse: () => {},
  });
  return null;
}

type Written = { key: string; newValue: string | null };
const write = (change: Partial<IslandSettings>): Written => {
  localStorage.setItem(STORAGE_KEY, JSON.stringify({ ...loadSettings(), ...change }));
  return { key: STORAGE_KEY, newValue: localStorage.getItem(STORAGE_KEY) };
};
const ask = (request: () => void): Written => {
  request();
  return { key: ISLAND_POSITION_RESET_STORAGE_KEY, newValue: localStorage.getItem(ISLAND_POSITION_RESET_STORAGE_KEY) };
};
const wait = (ms: number) => act(async () => { await new Promise((resolve) => setTimeout(resolve, ms)); });
const settle = async (arrived?: () => boolean) => {
  if (arrived) await until(arrived, 10_000);
  await wait(QUIET_MS);
};
const deliver = async (events: Written[], arrived?: () => boolean) => {
  await act(async () => { events.forEach((event) => window.dispatchEvent(new StorageEvent("storage", event))); });
  await settle(arrived);
};
const comeBack = async (arrived?: () => boolean) => {
  await act(async () => { document.dispatchEvent(new Event("visibilitychange")); });
  await settle(arrived);
};
const count = (command: string) => calls.filter((name) => name === command).length;
const shape = () => (native.autoForm ? "auto" : native.notch ? "notch" : native.fitNotch ? "notch-off-centre" : native.marginY >= 10 && native.underMenuBar ? "pill" : "top");

const results = document.getElementById("results")!;
const messages: string[] = [];
const check = (condition: unknown, message: string) => {
  if (!condition) throw new Error(`${message}：${JSON.stringify({ ...native, shape: shape() })}`);
  messages.push(`PASS ${message}`);
};

async function runChecks() {
  try {
    await settle(() => native.hydrated && shape() === "pill");
    check(shape() === "pill" && native.customPosition !== null, "开始时是药丸，停在拖到的位置");

    await deliver([write({ islandForm: "notch" }), ask(requestNotchRecenter), write({ islandForm: "pill" })], () => native.customPosition === null && shape() === "pill");
    check(loadSettings().islandForm === "pill" && shape() === "pill", "很快地换成刘海又换回药丸，三个事件挤在一起到，岛还是药丸");
    check(native.customPosition === null, "中间要过的回正中照样做");

    await deliver([write({ islandForm: "notch" }), ask(requestNotchRecenter)], () => shape() === "notch");
    check(shape() === "notch", "只选刘海时照样是刘海");
    await deliver([write({ islandForm: "pill" }), ask(requestIslandPositionReset)], () => shape() === "pill");
    check(shape() === "pill", "从刘海换回药丸");

    for (const islandForm of ["top", "notch", "auto", "pill"] as const) {
      write({ islandForm });
      await comeBack(() => shape() === islandForm);
      check(shape() === islandForm, `漏掉了换成 ${islandForm} 的事件，窗口再次可见时补上`);
    }

    const other = { marginY: 24, collapsedScale: 1.1, tuckStyle: "hidden", tuckLipHeight: 9, tuckLipWidth: 90, islandMonitor: "cursor", dragGrid: false } as const;
    write(other);
    const { islandMonitor, ...layout } = other;
    const allThere = () => Object.entries(layout).every(([key, value]) => native[key as keyof Native] === value) && native.monitorFollow === islandMonitor;
    await comeBack(allThere);
    check(allThere(), "顶部间距、缩放、贴边样式、露边宽高、跟随的屏、中线漏掉了也一起补上");

    failing.add("set_island_layout");
    await deliver([write({ islandForm: "top", marginY: 0 })], () => !failing.has("set_island_layout"));
    await comeBack(() => shape() === "top");
    check(shape() === "top", "布局发失败过一次，之后补发");

    failing.add("set_island_interaction");
    await deliver([write({ islandMonitor: "primary" })], () => !failing.has("set_island_interaction"));
    await comeBack(() => native.monitorFollow === "primary");
    check(native.monitorFollow === "primary", "跟随的屏发失败过一次，之后补发");

    native.customPosition = DRAGGED;
    const resets = count("reset_island_position");
    write({ islandForm: "pill" });
    await comeBack(() => shape() === "pill");
    check(shape() === "pill" && native.customPosition === DRAGGED && count("reset_island_position") === resets, "岛拖离正中时只补形态，不动位置");

    const sent = count("set_island_layout") + count("set_island_interaction");
    for (let round = 0; round < 3; round += 1) await comeBack();
    await deliver([{ key: STORAGE_KEY, newValue: localStorage.getItem(STORAGE_KEY) }]);
    check(count("set_island_layout") + count("set_island_interaction") === sent, "对得上时核对多少次都不再发");

    results.textContent = `${messages.join("\n")}\n\n全部 ${messages.length} 项检查通过。`;
    results.dataset.result = "passed";
  } catch (error) {
    results.textContent = `${messages.join("\n")}\nFAIL ${String(error)}`;
    results.dataset.result = "failed";
  }
}

trackIslandNotch();
createRoot(document.createElement("div")).render(<StrictMode><Island /></StrictMode>);
void runChecks();
