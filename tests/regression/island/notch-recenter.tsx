import { act, StrictMode, useState } from "react";
import { createRoot } from "react-dom/client";
import { mockIPC } from "@tauri-apps/api/mocks";
import { emit } from "@tauri-apps/api/event";
import { I18nProvider, LOCALE_STORAGE_KEY } from "../../../src/desktop/ui/i18n";
import { DEFAULT_SETTINGS } from "../../../src/desktop/ui/lib/settings/settingsDefaults";
import type { IslandSettings } from "../../../src/desktop/ui/lib/settings/types";
import { ISLAND_NOTCH_CHANGED_EVENT, ISLAND_POSITION_CHANGED_EVENT } from "../../../src/desktop/ui/windows/island/api";
import { trackIslandNotch } from "../../../src/desktop/ui/windows/island/notch";
import { ISLAND_POSITION_STORAGE_KEY } from "../../../src/desktop/ui/windows/island/storage";
import { useIslandWindow } from "../../../src/desktop/ui/windows/island/useIslandWindow";
import { IslandFormRow } from "../../../src/desktop/ui/windows/settings/sections/IslandFormRow";
import { until } from "../shared/pollUntil";

const DRAGGED = { x: 420, y: 60 };
const NOTCH = { width: 200, height: 32, simulated: false };
const calls: string[] = [];

localStorage.clear();
localStorage.setItem(LOCALE_STORAGE_KEY, "zh-CN");
localStorage.setItem(ISLAND_POSITION_STORAGE_KEY, JSON.stringify(DRAGGED));
Object.assign(globalThis, { isTauri: true, IS_REACT_ACT_ENVIRONMENT: true });
mockIPC((command) => {
  calls.push(command);
  return command === "set_island_interaction" ? "disabled" : null;
}, { shouldMockEvents: true });

const nativeSetItem = Storage.prototype.setItem;
Storage.prototype.setItem = function setItem(key: string, newValue: string) {
  nativeSetItem.call(this, key, newValue);
  window.dispatchEvent(new StorageEvent("storage", { key, newValue }));
};

let island: ReturnType<typeof useIslandWindow>;
let settings: IslandSettings;

function Harness() {
  const [current, setSettings] = useState<IslandSettings>({ ...DEFAULT_SETTINGS, islandForm: "top", marginY: 14 });
  settings = current;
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
  return <I18nProvider><IslandFormRow settings={current} onSettingsChange={setSettings} /></I18nProvider>;
}

trackIslandNotch();
createRoot(document.getElementById("fixture")!).render(<StrictMode><Harness /></StrictMode>);

const results = document.getElementById("results")!;
const messages: string[] = [];
const check = (condition: unknown, message: string) => {
  if (!condition) throw new Error(message);
  messages.push(`PASS ${message}`);
};
const wait = (ms: number) => act(async () => { await new Promise((resolve) => setTimeout(resolve, ms)); });
const send = (event: string, payload: unknown) => act(async () => { await emit(event, payload); });
const resets = () => calls.filter((command) => command === "reset_island_position").length;
const choose = (label: string) => act(async () => {
  [...document.querySelectorAll<HTMLButtonElement>(".settings-choice__option")].find((button) => button.textContent === label)!.click();
});

async function runChecks() {
  try {
    await until(() => document.querySelector(".settings-choice__option"));
    await wait(100);
    check(island.isPositionDetached, "开始时岛停在拖到的位置");

    await choose("悬空药丸");
    await wait(100);
    check(resets() === 0 && island.isPositionDetached, "选药丸时岛留在拖到的位置");

    await choose("刘海");
    await until(() => resets() === 1);
    check(resets() === 1 && !island.isPositionDetached, "选刘海时岛回到屏幕正中");
    check(localStorage.getItem(ISLAND_POSITION_STORAGE_KEY) === null, "拖到的位置不再记着，重启后也在正中");
    check(settings.islandForm === "notch" && settings.marginY === 14, "形态换成刘海，顶部间距保持用户调的值");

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
    check(island.isPositionDetached, "从刘海上开始拖动时，立刻按拖开的样子来画");

    results.textContent = `${messages.join("\n")}\n\n全部 ${messages.length} 项检查通过。`;
    results.dataset.result = "passed";
  } catch (error) {
    results.textContent = `${messages.join("\n")}\nFAIL ${String(error)}`;
    results.dataset.result = "failed";
  }
}

void runChecks();
