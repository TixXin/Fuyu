import { act, StrictMode } from "react";
import { createRoot, type Root } from "react-dom/client";
import { emit } from "@tauri-apps/api/event";
import "../../../src/desktop/ui/styles/tokens.css";
import { switchOff } from "../plugin/builtinsOffMocks";
import { until } from "../shared/pollUntil";
import { IslandApp } from "../../../src/desktop/ui/windows/island/IslandApp";
import { FOREGROUND_APP_CHANGED_EVENT, ISLAND_HOVER_CHANGED_EVENT } from "../../../src/desktop/ui/windows/island/api";
import { I18nProvider, LOCALE_STORAGE_KEY, preloadI18n } from "../../../src/desktop/ui/i18n";
import type { GameModeAppAction } from "../../../src/desktop/ui/lib/settings/gameModeApps";

Object.assign(globalThis, { isTauri: true, IS_REACT_ACT_ENVIRONMENT: true });
const original = new Map(Object.entries(localStorage).filter(([key]) => key.startsWith("fuyu-")));
const clear = () => Object.keys(localStorage).filter((key) => key.startsWith("fuyu-")).forEach((key) => localStorage.removeItem(key));
window.addEventListener("beforeunload", () => {
  clear();
  for (const [key, value] of original) localStorage.setItem(key, value);
});

let root: Root | null = null;
const send = (event: string, payload: unknown) => act(async () => { await emit(event, payload); });
const hover = (inside: boolean) => send(ISLAND_HOVER_CHANGED_EVENT, inside);
const inFront = (maximized: boolean) => send(FOREGROUND_APP_CHANGED_EVENT, { process: "notes.exe", name: "Notes", onIslandMonitor: true, maximized, isBrowser: false });
const wait = (ms: number) => act(async () => { await new Promise((resolve) => setTimeout(resolve, ms)); });
const state = () => {
  const island = document.querySelector("#root .island");
  if (island?.classList.contains("island--expanded")) return "expanded";
  if (island?.classList.contains("island--tucked")) return "tucked";
  return island?.classList.contains("island--preview") ? "preview" : "out";
};

const results = document.getElementById("results")!;
const messages: string[] = [];
const check = (condition: unknown, message: string) => {
  if (!condition) throw new Error(message);
  messages.push(`PASS ${message}`);
};
const settle = async (expected: string, message: string) => {
  await until(() => state() === expected, 3000);
  check(state() === expected, `${message}${state() === expected ? "" : `：应为 ${expected}，实际 ${state()}`}`);
};

async function withListedApp(name: string, action: GameModeAppAction, settings: Record<string, unknown>, run: () => Promise<void>) {
  clear();
  localStorage.setItem(LOCALE_STORAGE_KEY, "zh-CN");
  localStorage.setItem("fuyu-save-directory", "");
  localStorage.setItem("fuyu-qq-notification-access-requested", "true");
  localStorage.setItem("fuyu-settings", JSON.stringify({ hoverExpandDelayMs: 100, gameModeApps: [{ process: "notes.exe", name: "Notes", action }], ...settings }));
  await act(async () => {
    root = createRoot(document.getElementById("root")!);
    root.render(<StrictMode><I18nProvider><IslandApp /></I18nProvider></StrictMode>);
  });
  await until(() => document.querySelector("#root .island--collapsed"), 3000);
  await wait(50);
  await inFront(false);
  if (action !== "quiet") await settle("tucked", `${name}：名单里的软件在前台，岛贴边`);
  await run();
  await act(async () => {
    root?.unmount();
    root = null;
  });
}

const press = (target: HTMLElement, slidBy = 0) => act(async () => {
  const at = (clientY: number) => ({ bubbles: true, button: 0, pointerId: 1, clientX: 40, clientY, screenX: 800, screenY: 24 });
  target.dispatchEvent(new PointerEvent("pointerdown", at(8)));
  target.dispatchEvent(new PointerEvent("pointermove", at(8 + slidBy)));
  target.dispatchEvent(new PointerEvent("pointerup", at(8 + slidBy)));
  target.dispatchEvent(new MouseEvent("click", { ...at(8 + slidBy), detail: 1 }));
});

const part = (selector: string) => document.querySelector<HTMLElement>(`#root ${selector}`)!;

try {
  await preloadI18n("zh-CN", null);
  await switchOff([]);
  for (const action of ["both", "tuck"] as const) {
    await withListedApp(`点击展开，${action}`, action, { expandTrigger: "click" }, async () => {
      await hover(true);
      await settle("out", "…碰一下滑出来");
      await wait(900);
      check(state() === "out", "…只点击才展开时，停着不会自己展开");
      await press(part(".island__open-button"));
      await settle("expanded", "…碰出来之后点一下，面板打开");
      await inFront(false);
      await wait(1_200);
      check(state() === "expanded", "…并留着");
      await hover(false);
      await settle("tucked", "…鼠标离开后收起，重新贴边");
    });
    await withListedApp(`还没滑出来就点，${action}`, action, { expandTrigger: "click" }, async () => {
      await hover(true);
      check(state() === "tucked", "…鼠标刚碰到露出的边，岛还没动");
      await press(part(".island__surface"));
      await settle("expanded", "…这时点一下，面板打开");
      await wait(600);
      check(state() === "expanded", "…并留着");
    });
    await withListedApp(`滑出来的路上点，${action}`, action, { expandTrigger: "click" }, async () => {
      await hover(true);
      await settle("out", "…碰一下滑出来");
      await press(document.documentElement);
      await settle("expanded", "…胶囊还没滑到鼠标下面时点一下，面板打开");
      await wait(600);
      check(state() === "expanded", "…并留着");
    });
    await withListedApp(`岛在鼠标下面滑动时点，${action}`, action, { expandTrigger: "click" }, async () => {
      await hover(true);
      await settle("out", "…碰一下滑出来");
      await press(part(".island__open-button"), -14);
      await settle("expanded", "…鼠标没动、只是岛在滑，点一下不算拖动，面板打开");
      await wait(600);
      check(state() === "expanded", "…并留着");
    });
    await withListedApp(`悬停展开，${action}`, action, { expandTrigger: "hover" }, async () => {
      await hover(true);
      await settle("expanded", "…碰出来后停着，面板打开");
      await wait(900);
      check(state() === "expanded", "…并留着");
      await hover(false);
      await settle("tucked", "…鼠标离开后收起，重新贴边");
    });
    await withListedApp(`占满屏幕，${action}`, action, { expandTrigger: "hover" }, async () => {
      await inFront(true);
      await wait(50);
      check(document.querySelector("#root .island--tucked-hidden"), "…最大化时完全藏起");
    });
  }
  await withListedApp("悬停预览", "both", { expandTrigger: "preview" }, async () => {
    await hover(true);
    await settle("preview", "…碰出来后停着，出预览");
    await hover(false);
    await settle("tucked", "…鼠标离开后重新贴边");
  });
  await withListedApp("只勿扰", "quiet", { expandTrigger: "hover" }, async () => {
    await hover(true);
    await settle("expanded", "只勿扰的软件没占满屏幕时，悬停照样展开");
    await hover(false);
    await settle("out", "…鼠标离开后收起");
    await inFront(true);
    await hover(true);
    await wait(800);
    check(state() === "out", "…占满屏幕时照旧不展开");
  });
  results.textContent = `${messages.join("\n")}\nALL PASS`;
  document.documentElement.dataset.testResult = "passed";
} catch (error) {
  results.textContent = `${messages.join("\n")}\nFAIL ${error instanceof Error ? error.message : String(error)}`;
  document.documentElement.dataset.testResult = "failed";
  console.error(error);
}
