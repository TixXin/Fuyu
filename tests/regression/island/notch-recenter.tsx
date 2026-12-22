import { act, StrictMode } from "react";
import { createRoot } from "react-dom/client";
import { mockIPC } from "@tauri-apps/api/mocks";
import { emit } from "@tauri-apps/api/event";
import { I18nProvider, LOCALE_STORAGE_KEY } from "../../../src/desktop/ui/i18n";
import { DEFAULT_SETTINGS } from "../../../src/desktop/ui/lib/settings/settingsDefaults";
import { STORAGE_KEY, loadSettings } from "../../../src/desktop/ui/lib/settings/storage";
import { useIslandSettings } from "../../../src/desktop/ui/lib/settings/useIslandSettings";
import type { IslandSettings } from "../../../src/desktop/ui/lib/settings/types";
import { ISLAND_NOTCH_CHANGED_EVENT, ISLAND_POSITION_CHANGED_EVENT, ISLAND_POSITION_CLEARED_EVENT } from "../../../src/desktop/ui/windows/island/api";
import { trackIslandNotch } from "../../../src/desktop/ui/windows/island/notch";
import { ISLAND_POSITION_STORAGE_KEY } from "../../../src/desktop/ui/windows/island/storage";
import { useIslandWindow } from "../../../src/desktop/ui/windows/island/useIslandWindow";
import { IslandFormsPicker } from "../../../src/desktop/ui/windows/onboarding/IslandFormsPicker";
import { IslandFormRow } from "../../../src/desktop/ui/windows/settings/sections/IslandFormRow";
import { until } from "../shared/pollUntil";

const DRAGGED = { x: 420, y: 60 };
const NOTCH = { width: 200, height: 32, simulated: false };
const calls: { command: string; fitNotch?: boolean; marginY?: number }[] = [];
let edge = "top";
let dragStarts: boolean | Promise<boolean> = true;

localStorage.clear();
localStorage.setItem(LOCALE_STORAGE_KEY, "zh-CN");
localStorage.setItem(ISLAND_POSITION_STORAGE_KEY, JSON.stringify(DRAGGED));
localStorage.setItem(STORAGE_KEY, JSON.stringify({ ...DEFAULT_SETTINGS, islandForm: "top", marginY: 14 }));
Object.assign(globalThis, { isTauri: true, IS_REACT_ACT_ENVIRONMENT: true });
mockIPC((command, payload) => {
  const { fitNotch, marginY } = ((payload ?? {}) as { layout?: { fitNotch: boolean; marginY: number } }).layout ?? {};
  calls.push({ command, fitNotch, marginY });
  if (command === "get_island_edge") return edge;
  if (command === "start_island_drag") return dragStarts;
  return command === "set_island_interaction" ? "disabled" : null;
}, { shouldMockEvents: true });

let listening: Promise<unknown> = Promise.resolve();
const internals = (window as unknown as { __TAURI_INTERNALS__: { invoke: (command: string, args?: { event?: string }, options?: unknown) => Promise<unknown> } }).__TAURI_INTERNALS__;
const nativeInvoke = internals.invoke;
internals.invoke = async (command, args, options) => {
  if (command === "plugin:event|listen" && args?.event === ISLAND_POSITION_CHANGED_EVENT) await listening;
  return nativeInvoke(command, args, options);
};

const nativeSetItem = Storage.prototype.setItem;
Storage.prototype.setItem = function setItem(key: string, newValue: string) {
  nativeSetItem.call(this, key, newValue);
  window.dispatchEvent(new StorageEvent("storage", { key, newValue }));
};

let island: ReturnType<typeof useIslandWindow>;
const firstFrames: boolean[] = [];

function Island() {
  const [current, setSettings] = useIslandSettings();
  island = useIslandWindow({
    mode: "collapsed",
    isTucked: false,
    settings: current,
    setSettings,
    expandedIslandHeight: 300,
    expandedIslandWidth: 400,
    collapsedIslandWidth: 240,
    ready: true,
    onCollapse: () => {},
  });
  firstFrames.push(island.isPositionDetached);
  return null;
}

function SettingsPage() {
  const [current, setSettings] = useIslandSettings();
  const change = (next: IslandSettings) => setSettings(next);
  return (
    <I18nProvider>
      <IslandFormRow settings={current} onSettingsChange={change} />
      <div data-picker><IslandFormsPicker settings={current} onSettingsChange={change} /></div>
    </I18nProvider>
  );
}

trackIslandNotch();
const islandHost = document.createElement("div");
let islandRoot = createRoot(islandHost);
islandRoot.render(<StrictMode><Island /></StrictMode>);
createRoot(document.getElementById("fixture")!).render(<StrictMode><SettingsPage /></StrictMode>);

const results = document.getElementById("results")!;
const messages: string[] = [];
const check = (condition: unknown, message: string) => {
  if (!condition) throw new Error(message);
  messages.push(`PASS ${message}`);
};
const wait = (ms: number) => act(async () => { await new Promise((resolve) => setTimeout(resolve, ms)); });
const send = (event: string, payload: unknown) => act(async () => { await emit(event, payload); });
const resets = () => calls.filter(({ command }) => command === "reset_island_position").length;
const choose = (label: string) => act(async () => {
  [...document.querySelectorAll<HTMLButtonElement>(".settings-choice__option")].find((button) => button.textContent === label)!.click();
});

const pick = (id: string) => act(async () => {
  document.querySelector<HTMLButtonElement>(`[data-island-form="${id}"]`)!.click();
});
const recentred = async (from: number) => {
  await until(() => calls.slice(from).some(({ command }) => command === "reset_island_position"));
  const steps = calls.slice(from).filter(({ command }) => command === "set_island_layout" || command === "reset_island_position");
  const reset = steps.findIndex(({ command }) => command === "reset_island_position");
  const before = steps.slice(0, reset);
  return before.length > 0 && before.every(({ fitNotch, marginY }) => fitNotch === true && marginY === 0);
};
const nativeFrame = window.requestAnimationFrame;
const holdFrames = () => {
  const held: FrameRequestCallback[] = [];
  window.requestAnimationFrame = (callback) => held.push(callback) + 1_000_000;
  return () => {
    window.requestAnimationFrame = nativeFrame;
    held.forEach((callback) => nativeFrame(callback));
  };
};

async function runChecks() {
  try {
    await until(() => document.querySelector(".settings-choice__option"));
    await wait(100);
    check(island.isPositionDetached, "开始时岛停在拖到的位置");

    await choose("悬空药丸");
    await wait(100);
    check(resets() === 0 && island.isPositionDetached, "选药丸时岛留在拖到的位置");

    let from = calls.length;
    const releaseFrames = holdFrames();
    await choose("刘海");
    check(await recentred(from), "先换成刘海的布局，再回正中；岛藏着、不出画面帧时也一样");
    releaseFrames();
    await wait(100);
    check(resets() === 1 && !island.isPositionDetached, "选刘海时岛回到屏幕正中");
    check(localStorage.getItem(ISLAND_POSITION_STORAGE_KEY) === null, "拖到的位置不再记着，重启后也在正中");
    check(loadSettings().islandForm === "notch" && loadSettings().marginY === 14, "形态换成刘海，顶部间距保持用户调的值");

    await choose("刘海");
    await wait(100);
    check(resets() === 1, "已经在正中时再选刘海，不重复摆放");

    await send(ISLAND_POSITION_CHANGED_EVENT, DRAGGED);
    check(island.isPositionDetached && resets() === 1, "之后再拖开，岛照样停在拖到的位置");

    await send(ISLAND_NOTCH_CHANGED_EVENT, NOTCH);
    check(!island.isPositionDetached, "外接屏没了、岛落到主屏刘海上时，按刘海来画");
    check(localStorage.getItem(ISLAND_POSITION_STORAGE_KEY) !== null, "外接屏上的位置还记着");
    await send(ISLAND_NOTCH_CHANGED_EVENT, null);
    check(island.isPositionDetached, "外接屏接回来、岛离开刘海后，按拖开的位置来画");

    await send(ISLAND_NOTCH_CHANGED_EVENT, NOTCH);
    await act(async () => { island.startIslandDrag(); });
    check(island.isPositionDetached, "从刘海上拖起来后，按拖开的样子来画");

    await send(ISLAND_NOTCH_CHANGED_EVENT, { ...NOTCH });
    dragStarts = false;
    await act(async () => { island.startIslandDrag(); });
    check(!island.isPositionDetached, "岛没有真的拖起来时，刘海外框照样画着");
    dragStarts = true;

    let answerDrag: (started: boolean) => void = () => {};
    dragStarts = new Promise((resolve) => { answerDrag = resolve; });
    await act(async () => { island.startIslandDrag(); });
    await send(ISLAND_POSITION_CLEARED_EVENT, null);
    await act(async () => { answerDrag(true); });
    await wait(20);
    check(!island.isPositionDetached, "刚拖起来就松手回到正中，拖动的回答晚到时，刘海外框照样画着");
    dragStarts = true;
    await send(ISLAND_POSITION_CHANGED_EVENT, DRAGGED);
    await send(ISLAND_NOTCH_CHANGED_EVENT, { ...NOTCH });

    await act(async () => { islandRoot.unmount(); });
    firstFrames.length = 0;
    let startListening: (value: unknown) => void = () => {};
    listening = new Promise((resolve) => { startListening = resolve; });
    const mounted = calls.length;
    const interactions = () => calls.slice(mounted).filter(({ command }) => command === "set_island_interaction").length;
    islandRoot = createRoot(islandHost);
    await act(async () => { islandRoot.render(<StrictMode><Island /></StrictMode>); });
    check(firstFrames.length > 0 && !firstFrames.includes(true), "一开始就在刘海上时，第一帧就按刘海来画");
    await wait(100);
    const early = interactions();
    startListening(null);
    await until(() => interactions() > 0);
    check(early === 0, "先听着位置变化再把存着的位置交给后端，写回的编号不会漏掉");
    await send(ISLAND_NOTCH_CHANGED_EVENT, null);

    await pick("pill");
    await wait(100);
    check(resets() === 1 && island.isPositionDetached, "引导页里选药丸，岛留在拖到的位置");
    from = calls.length;
    await pick("notch");
    check(await recentred(from), "引导页里选刘海，也是先换布局再回正中");

    await pick("pill");
    edge = "bottom";
    await send("island-edge-changed", "bottom");
    await wait(100);
    from = calls.length;
    await pick("notch");
    check(await recentred(from), "岛贴在底部时在引导页选刘海，顺序也一样");
    check(loadSettings().marginY === 14, "从底部切到刘海，也不动用户调的顶部间距");
    edge = "top";
    await send("island-edge-changed", "top");
    await wait(100);

    await pick("pill");
    await wait(100);
    const alreadyReset = resets();
    from = calls.length;
    Object.defineProperty(document, "visibilityState", { configurable: true, get: () => "hidden" });
    const releaseHidden = holdFrames();
    await pick("notch");
    await wait(100);
    const hiddenLayout = calls.slice(from).find(({ command }) => command === "set_island_layout");
    Reflect.deleteProperty(document, "visibilityState");
    releaseHidden();
    check(hiddenLayout?.fitNotch === true && resets() === alreadyReset, "岛在正中、藏在托盘里时选刘海，不等显示出来就换好形态");
    await wait(100);

    results.textContent = `${messages.join("\n")}\n\n全部 ${messages.length} 项检查通过。`;
    results.dataset.result = "passed";
  } catch (error) {
    results.textContent = `${messages.join("\n")}\nFAIL ${String(error)}`;
    results.dataset.result = "failed";
  }
}

void runChecks();
