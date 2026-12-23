import { act } from "react";
import { createRoot } from "react-dom/client";
import { mockIPC, mockWindows } from "@tauri-apps/api/mocks";
import "../../../src/desktop/ui/styles/tokens.css";
import "../../../src/desktop/ui/styles/base.css";
import { TodosGate } from "../../../src/desktop/ui/features/todos/TodosGate";
import { DESKTOP_WIDGETS_STORAGE_KEY, type DesktopWidgetsSettings } from "../../../src/desktop/ui/features/desktop-widgets/types";
import { I18nProvider, LOCALE_STORAGE_KEY } from "../../../src/desktop/ui/i18n";
import { DEFAULT_SETTINGS } from "../../../src/desktop/ui/lib/settings/settings";
import { until } from "../shared/pollUntil";

const automated = new URLSearchParams(location.search).has("test");
Object.assign(globalThis, { isTauri: true, IS_REACT_ACT_ENVIRONMENT: automated });

const MONITOR = { key: "0,0:1280x560", name: "DISPLAY1", width: 1280, height: 560, scaleFactor: 1, isPrimary: true };
const SETTINGS: DesktopWidgetsSettings = {
  enabled: true,
  monitorKey: MONITOR.key,
  locked: false,
  opacity: 84,
  widgets: [
    { id: "system-status", size: "s", x: 32, y: 8, width: 128, height: 96 },
    { id: "todos", size: "m", x: 32, y: 160, width: 320, height: 176 },
    { id: "next-meeting", size: "l", x: 384, y: 40 },
    { id: "todos#min", widgetId: "todos", size: "s", x: 32, y: 384, width: 128, height: 96 },
    { id: "clipboard-recent", size: "m", x: 1072, y: 184, width: 192, height: 128 },
    { id: "shelf", size: "s", x: 1072, y: 384, width: 128, height: 96 },
    { id: "timer", size: "s", x: 736, y: 40, width: 128, height: 96 },
    { id: "lyrics", size: "m", x: 736, y: 168 },
    { id: "weather", size: "m", x: 736, y: 368 },
    { id: "music", size: "m", x: 384, y: 384 },
    { id: "panel", size: "s", x: 1072, y: 40, width: 128, height: 96, pluginId: "@someone/plain-notes" },
  ],
};

localStorage.clear();
localStorage.setItem(LOCALE_STORAGE_KEY, "zh-CN");
localStorage.setItem("fuyu-settings", JSON.stringify({ ...DEFAULT_SETTINGS, islandMotion: "none" }));
localStorage.setItem(DESKTOP_WIDGETS_STORAGE_KEY, JSON.stringify(SETTINGS));

let hitRects: { x: number; y: number; width: number; height: number }[] = [];
mockIPC((command, args) => {
  switch (command) {
    case "set_desktop_widget_rects":
      hitRects = (args as { rects: typeof hitRects }).rects;
      return null;
    case "get_plugin_host_connection":
      return { enabled: false, port: null, token: null, generation: 0 };
    case "list_plugin_views":
      return { views: [], status: [] };
    case "get_builtin_plugins":
      return ["calendar", "music", "timer", "clipboard", "file-shelf", "weather"].map((id) => ({ id, kind: "builtin", enabled: id !== "weather", background: [], config: {} }));
    case "list_desktop_widget_monitors":
      return [MONITOR, { ...MONITOR, key: "1280,0:1280x560", name: "DISPLAY2", isPrimary: false }];
    default:
      return null;
  }
}, { shouldMockEvents: true });
mockWindows("desktop-widgets", "main");

const { DesktopWidgetsApp } = await import("../../../src/desktop/ui/windows/desktop-widgets/DesktopWidgetsApp");

const stage = document.getElementById("stage")!;
const results = document.getElementById("results")!;
const messages: string[] = [];
function check(condition: unknown, label: string) {
  if (!condition) throw new Error(label);
  messages.push(`PASS ${label}`);
}
const card = (id: string) => stage.querySelector<HTMLElement>(`[data-instance='${id}']`);
const stored = () => JSON.parse(localStorage.getItem(DESKTOP_WIDGETS_STORAGE_KEY)!) as DesktopWidgetsSettings;
const settled = () =>
  until(() => SETTINGS.widgets.every(({ id }) => card(id)?.querySelector(id === "weather" || id === "panel" ? ".desktop-widget-card__body > *" : ".desktop-widget-card__body .island-widget")) && !stage.querySelector("[data-waking]") && Boolean(card("system-status")?.querySelector(".sys-status__rings")));
const mount = () =>
  createRoot(stage).render(
    <I18nProvider>
      <TodosGate>
        <DesktopWidgetsApp monitorKey={MONITOR.key} />
      </TodosGate>
    </I18nProvider>,
  );

function checkBars(when: string) {
  for (const { id } of SETTINGS.widgets) {
    const own = card(id)!.getBoundingClientRect();
    const bar = card(id)!.querySelector(".desktop-widget-card__bar")!.getBoundingClientRect();
    check(bar.bottom <= own.top + 1.5 || bar.top >= own.bottom - 1.5, `${when}：${id} 的工具条在卡片外面，不压任何内容`);
    const buttons = [...card(id)!.querySelectorAll<HTMLElement>(".desktop-widget-card__bar button")];
    const areas = buttons.map((button) => button.getBoundingClientRect());
    check(areas.every((area, index) => area.left >= bar.left - 0.5 && area.right <= bar.right + 0.5 && (index === 0 || area.left >= areas[index - 1]!.right)), `${when}：${id} 的按钮排得下、互不重叠`);
    check(buttons.every((button) => getComputedStyle(button).pointerEvents === "none"), `${when}：${id} 没悬停时工具条不接点击`);
    check(buttons.every((button) => getComputedStyle(button).backgroundColor !== "rgba(0, 0, 0, 0)"), `${when}：${id} 的按钮有底色，在卡片外的壁纸上看得清`);
  }
}

function checkReachable(when: string) {
  for (const { id } of SETTINGS.widgets) {
    const node = card(id)!;
    const bar = node.querySelector<HTMLElement>(".desktop-widget-card__bar")!;
    bar.querySelector("button")!.focus();
    check(getComputedStyle(bar).pointerEvents === "auto" && Boolean(bar.querySelector("[data-action='move-monitor']")), `${when}：${id} 的工具条已显示，多屏时带移屏按钮`);
    const missed = [...node.querySelectorAll<HTMLElement>("button")].filter((button) => {
      const area = button.getBoundingClientRect();
      return area.width > 0 && !button.contains(document.elementFromPoint(area.left + area.width / 2, area.top + area.height / 2));
    });
    check(missed.length === 0, `${when}：${id} 上每个按钮的中心都点得到 ${missed.map((button) => button.getAttribute("aria-label")).join("、")}`);
    (document.activeElement as HTMLElement).blur();
  }
}

const clickable = (x: number, y: number) => hitRects.some((area) => x >= area.x && x < area.x + area.width && y >= area.y && y < area.y + area.height);
const barCentres = (id: string) =>
  [...card(id)!.querySelectorAll(".desktop-widget-card__bar button")].map((button) => button.getBoundingClientRect()).map((area) => [area.left + area.width / 2, area.top + area.height / 2] as const);

async function checkHitArea() {
  await until(() => hitRects.length >= SETTINGS.widgets.length);
  check(SETTINGS.widgets.every(({ id }) => barCentres(id).every(([x, y]) => !clickable(x, y))), "没悬停时工具条那一条不在可点区里，下面的桌面点得到");
  const node = card("todos#min")!;
  await act(async () => { node.dispatchEvent(new PointerEvent("pointerover", { bubbles: true })); });
  await until(() => barCentres("todos#min").every(([x, y]) => clickable(x, y)));
  const own = node.getBoundingClientRect();
  const bar = node.querySelector(".desktop-widget-card__bar")!.getBoundingClientRect();
  check(bar.bottom >= own.top && bar.left <= own.left && bar.right >= own.right, "悬停时工具条进可点区，并且和卡片接着，鼠标移过去不断");
  await act(async () => { node.dispatchEvent(new PointerEvent("pointerout", { bubbles: true })); });
  await until(() => barCentres("todos#min").every(([x, y]) => !clickable(x, y)));
  check(true, "鼠标离开后工具条那一条退出可点区");
}

async function run() {
  try {
    await act(async () => { mount(); });
    await settled();
    await checkHitArea();
    checkBars("中文");
    checkReachable("中文");
    check(["todos", "todos#min"].every((id) => card(id)!.querySelectorAll(".island-widget-open").length === 2), "两张待办卡片都有「+」和「↗」");
    const top = card("system-status")!;
    check(top.querySelector(".desktop-widget-card__bar")!.getBoundingClientRect().top >= top.getBoundingClientRect().bottom - 1.5, "顶上放不下时工具条在卡片下面");
    const before = stored().widgets.find((item) => item.id === "todos")!;
    const order = stored().widgets.map((item) => item.id).join();
    await act(async () => { card("todos")!.querySelector<HTMLButtonElement>("[data-action='remove']")!.click(); });
    await until(() => !card("todos"));
    const undo = (await until(() => stage.querySelector<HTMLButtonElement>("[data-action='toast-undo']")))!;
    check(undo.textContent === "撤销", "移除后的提示带「撤销」");
    await act(async () => { undo.click(); });
    await until(() => Boolean(card("todos")));
    check(
      JSON.stringify(stored().widgets.find((item) => item.id === "todos")) === JSON.stringify(before) && stored().widgets.map((item) => item.id).join() === order && !stage.querySelector(".desktop-widgets-toast"),
      "撤销把卡片放回原来的位置和次序",
    );
    await act(async () => {
      localStorage.setItem(LOCALE_STORAGE_KEY, "en");
      window.dispatchEvent(new StorageEvent("storage", { key: LOCALE_STORAGE_KEY, newValue: "en" }));
    });
    await until(() => !/[\u4e00-\u9fff]/.test(stage.textContent + [...stage.querySelectorAll("[aria-label]")].map((node) => node.getAttribute("aria-label")).join()));
    await settled();
    checkBars("English");
    checkReachable("English");
    results.textContent = `${messages.join("\n")}\n\n全部 ${messages.length} 项检查通过。`;
    results.dataset.result = "passed";
  } catch (error) {
    results.textContent = `${messages.join("\n")}\nFAIL ${String(error)}`;
    results.dataset.result = "failed";
  }
}

if (automated) await run();
else {
  mount();
  results.textContent = "";
}
