import { act, StrictMode } from "react";
import { createRoot } from "react-dom/client";
import { emit } from "@tauri-apps/api/event";
import "../../../src/desktop/ui/styles/tokens.css";
import "../../../src/desktop/ui/styles/fonts.css";
import "../../../src/desktop/ui/styles/base.css";
import { SettingsWindow } from "../../../src/desktop/ui/windows/settings/SettingsWindow";
import { saveSettingsLayout } from "../../../src/desktop/ui/windows/settings/island-first/storage";
import { loadSideDocks } from "../../../src/desktop/ui/lib/settings/sideDocks";
import { loadDesktopWidgetsSettings } from "../../../src/desktop/ui/features/desktop-widgets/storage";
import { I18nProvider, LOCALE_STORAGE_KEY } from "../../../src/desktop/ui/i18n";
import "../shared/settingsMocks";
import { until } from "../shared/pollUntil";

const FIRST_LOAD_MS = 10_000;
const query = new URLSearchParams(location.search);
const english = location.pathname.includes("-en.");
Object.assign(globalThis, { isTauri: true, IS_REACT_ACT_ENVIRONMENT: true });
const original = new Map(Object.entries(localStorage).filter(([key]) => key.startsWith("fuyu-")));
const clear = () => {
  for (const key of Object.keys(localStorage).filter((key) => key.startsWith("fuyu-"))) localStorage.removeItem(key);
};
window.addEventListener("beforeunload", () => {
  clear();
  for (const [key, value] of original) localStorage.setItem(key, value);
});
clear();
localStorage.setItem(LOCALE_STORAGE_KEY, english ? "en" : "zh-CN");
localStorage.setItem("fuyu-save-directory", "");
saveSettingsLayout("classic");

const native = { island: query.get("island") !== "off", allowed: query.get("notifications") !== "off", trayIcon: true, switches: [] as boolean[], asked: 0 };
type Invoke = (command: string, args?: unknown, options?: unknown) => Promise<unknown>;
const internals = (window as unknown as { __TAURI_INTERNALS__: { invoke: Invoke } }).__TAURI_INTERNALS__;
const others = internals.invoke;
internals.invoke = async (command, args, options) => {
  switch (command) {
    case "get_desktop_forms": return { island: native.island, notificationsAllowed: native.allowed };
    case "set_island_enabled":
      native.island = (args as { enabled: boolean }).enabled;
      native.switches.push(native.island);
      return null;
    case "request_notification_access":
      native.asked += 1;
      native.allowed = true;
      return true;
    case "get_tray_icon_visible": return native.trayIcon;
    default: return others(command, args, options);
  }
};

const messages: string[] = [];
const check = (condition: unknown, message: string) => {
  if (!condition) throw new Error(message);
  messages.push(`PASS ${message}`);
};
const label = english
  ? { group: "What's on your desktop", island: "Island", notifications: "System notifications", widgets: "Desktop widgets", docks: "Side docks", tray: "Show icon in the system tray" }
  : { group: "桌面上显示什么", island: "灵动岛", notifications: "系统通知", widgets: "桌面组件", docks: "侧边翼", tray: "在托盘显示图标" };
const row = (title: string) => [...document.querySelectorAll<HTMLElement>(".settings-row")].find((item) => item.querySelector(".settings-row__title")?.textContent === title);
const toggle = (title: string) => row(title)?.querySelector<HTMLInputElement>("input[role='switch']") ?? null;
const bar = () => row(label.island)?.querySelector<HTMLElement>(".settings-confirm-bar") ?? null;
const barButton = (index: number) => bar()?.querySelectorAll<HTMLButtonElement>("button")[index];
const click = async (target: HTMLElement | null | undefined) => {
  if (!target) throw new Error("Nothing to click");
  await act(async () => { target.click(); });
};
const shown = (title: string, checked: boolean) => until(() => toggle(title)?.checked === checked);
const group = () => [...document.querySelectorAll<HTMLElement>(".settings-group")].find((item) => item.querySelector(".settings-group__title")?.textContent === label.group);
const overflowing = () => [...(group()?.querySelectorAll<HTMLElement>(".settings-row, .settings-confirm-bar") ?? [])].filter((item) => item.scrollWidth > item.clientWidth + 1).length;

try {
  const root = document.getElementById("root")!;
  await act(async () => { createRoot(root).render(<StrictMode><I18nProvider><SettingsWindow /></I18nProvider></StrictMode>); });
  await until(() => Boolean(document.querySelector(".settings-sidebar__item[data-category='general']")), FIRST_LOAD_MS);
  await click(document.querySelector<HTMLElement>(".settings-sidebar__item[data-category='general']"));
  await until(() => Boolean(toggle(label.island)), FIRST_LOAD_MS);

  if (!query.has("show")) {
    check(toggle(label.island)?.checked === true && toggle(label.widgets)?.checked === false && toggle(label.docks)?.checked === false, "An untouched install shows the island and neither desktop widgets nor side docks");
    check(toggle(label.tray)?.disabled === false && !row(label.notifications), "While the island is on the tray icon can be hidden and nothing asks about notifications");

    await click(toggle(label.island));
    check(bar() !== null && native.switches.length === 0, "Turning the island off first says what changes and does nothing yet");
    await click(barButton(0));
    check(bar() === null && toggle(label.island)?.checked === true && native.switches.length === 0, "Cancel keeps the island");

    native.allowed = false;
    await act(async () => { window.dispatchEvent(new Event("focus")); });
    const before = bar();
    await click(toggle(label.island));
    await until(() => Boolean(row(label.notifications)));
    check(before === null && bar() !== null, "Without notification access the warning comes before the island goes");
    await click(row(label.notifications)?.querySelector<HTMLButtonElement>("button"));
    await until(() => !row(label.notifications));
    check(native.asked === 1 && bar() !== null, "Allowing notifications clears the warning and keeps the question open");

    await click(barButton(1));
    await shown(label.island, false);
    check(native.switches.join() === "false" && bar() === null, "Confirming turns the island off once");
    await until(() => toggle(label.tray)?.disabled === true);
    check(toggle(label.tray)?.checked === true, "While the island is off the tray icon is shown and cannot be hidden");

    await act(async () => { native.island = true; await emit("desktop-forms-changed", { island: true }); });
    await shown(label.island, true);
    check(toggle(label.tray)?.disabled === false, "Bringing the island back from the tray updates this page");

    await click(toggle(label.widgets));
    check(loadDesktopWidgetsSettings().enabled && toggle(label.widgets)?.checked === true, "Desktop widgets turn on by themselves");
    await click(toggle(label.docks));
    check(loadSideDocks().right.enabled && !loadSideDocks().left.enabled && toggle(label.docks)?.checked === true, "Side docks start on the right when no page was placed yet");
    await click(toggle(label.docks));
    check(!loadSideDocks().right.enabled && native.switches.length === 1, "Each form switches on its own");
  }

  native.allowed = false;
  await act(async () => { window.dispatchEvent(new Event("focus")); });
  if (native.island) await click(toggle(label.island));
  await until(() => Boolean(row(label.notifications)));
  const spills: string[] = [];
  if (!query.has("show")) {
    for (const width of [1120, 860, 680]) {
      root.style.width = `${width}px`;
      await act(() => new Promise<void>((resolve) => requestAnimationFrame(() => requestAnimationFrame(() => resolve()))));
      if (overflowing() > 0) spills.push(String(width));
    }
    root.removeAttribute("style");
  }
  check(spills.length === 0, `The rows and the question fit every window width${spills.length > 0 ? ` (not ${spills.join(", ")})` : ""}`);
  document.getElementById("results")!.textContent = messages.join("\n");
  document.documentElement.dataset.testResult = "passed";
} catch (error) {
  document.getElementById("results")!.textContent = [...messages, `FAIL ${error instanceof Error ? error.message : String(error)}`].join("\n");
  document.documentElement.dataset.testResult = "failed";
}
