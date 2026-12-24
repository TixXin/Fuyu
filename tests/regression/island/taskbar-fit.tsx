import { act, StrictMode } from "react";
import { createRoot } from "react-dom/client";
import { emit } from "@tauri-apps/api/event";
import "../../../src/desktop/ui/styles/tokens.css";
import { switchOff } from "../plugin/builtinsOffMocks";
import { until } from "../shared/pollUntil";
import { IslandApp } from "../../../src/desktop/ui/windows/island/IslandApp";
import { I18nProvider, LOCALE_STORAGE_KEY, type LocaleCode } from "../../../src/desktop/ui/i18n";
import type { IslandTaskbar } from "../../../src/desktop/ui/lib/settings/api";

Object.assign(globalThis, { isTauri: true, IS_REACT_ACT_ENVIRONMENT: true });
const params = new URLSearchParams(location.search);
const original = new Map(Object.entries(localStorage).filter(([key]) => key.startsWith("fuyu-")));
window.addEventListener("beforeunload", () => {
  for (const key of Object.keys(localStorage).filter((key) => key.startsWith("fuyu-"))) localStorage.removeItem(key);
  for (const [key, value] of original) localStorage.setItem(key, value);
});
for (const key of original.keys()) localStorage.removeItem(key);
localStorage.setItem("fuyu-save-directory", "");
localStorage.setItem(LOCALE_STORAGE_KEY, (params.get("lang") ?? "zh-CN") as LocaleCode);
localStorage.setItem("fuyu-settings", JSON.stringify({ expandTrigger: "click", themeMode: "dark", showTitle: true, taskbarLook: "theme" }));

const results = document.getElementById("results")!;
const messages: string[] = [];
const check = (condition: unknown, message: string) => {
  if (!condition) throw new Error(message);
  messages.push(`PASS ${message}`);
};
const $ = <T extends HTMLElement = HTMLElement>(selector: string) => document.querySelector<T>(`#root ${selector}`);
const bar = () => $(".island__collapsed");
const width = () => bar()?.offsetWidth ?? 0;
const icon = () => $(".island__taskbar-icon");
const onTaskbar = (next: Partial<IslandTaskbar>) => act(async () => {
  await emit("island-taskbar-changed", { docked: true, placed: true, reason: null, light: false, lift: 49, roomLeft: 900, roomRight: 900, room: 0, iconOnly: false, ...next });
});
const room = (value: number) => onTaskbar({ room: value });

async function checkFit() {
  await room(900);
  check(await until(() => !icon() && width() >= 280, 3_000), `有空位时是整条（${width()}）`);
  const whole = width();
  await room(200);
  check(await until(() => width() > 0 && width() <= 200, 3_000) && !icon(), `空位只有 200 时收起条收窄到放得下（${width()}）`);
  check([...bar()!.children].every((child) => child.getBoundingClientRect().right <= bar()!.getBoundingClientRect().right + 0.5), "收窄后内容都在收起条里");
  await room(90);
  check(await until(icon, 3_000) && width() === 44, `再放不下就缩成一个图标大小的入口（${width()}）`);
  check(icon()!.querySelector(".island__mark-light, .island__pulse") && icon()!.textContent === "", "入口里只有状态灯那一格");
  check(Boolean(icon()!.getAttribute("aria-label")), "入口有给读屏的名字");
  await room(170);
  check(icon(), "空位刚过界时不变回整条");
  await act(async () => { icon()!.click(); });
  check(await until(() => $(".island-taskbar-panel--open .island--expanded"), 5_000) && icon(), "点图标展开面板，图标留在任务栏里");
  await room(900);
  await act(async () => { window.dispatchEvent(new KeyboardEvent("keydown", { key: "Escape", bubbles: true })); });
  check(await until(() => !icon() && width() === whole, 5_000), `有空位后自动变回原来那么宽（${width()}）`);
  await room(90);
  await until(icon, 3_000);
  await onTaskbar({ placed: false, reason: "noRoom", lift: 0 });
  check(await until(() => !icon() && width() === whole, 3_000), "连图标都放不下、改贴底边时是整条");
}

await switchOff([]);
await act(async () => {
  createRoot(document.getElementById("root")!).render(<StrictMode><I18nProvider><IslandApp /></I18nProvider></StrictMode>);
});
await until(() => $(".island--collapsed"), 5_000);
if (params.has("room")) {
  await room(Number(params.get("room")));
} else {
  try {
    await checkFit();
    messages.push("ALL PASS");
    document.documentElement.dataset.testResult = "passed";
  } catch (error) {
    messages.push(`FAIL ${String(error)}`);
    document.documentElement.dataset.testResult = "failed";
    console.error(error);
  } finally {
    results.textContent = messages.join("\n");
  }
}
