import { act } from "react";
import { createRoot } from "react-dom/client";
import { mockIPC, mockWindows } from "@tauri-apps/api/mocks";
import "../../../src/desktop/ui/styles/tokens.css";
import "../../../src/desktop/ui/styles/base.css";
import { TodosGate } from "../../../src/desktop/ui/features/todos/TodosGate";
import { DESKTOP_WIDGETS_STORAGE_KEY, type DesktopWidgetsSettings } from "../../../src/desktop/ui/features/desktop-widgets/types";
import { updatePluginNames } from "../../../src/desktop/ui/features/plugin-kernel/pluginNames";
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
    { id: "month-calendar", size: "l", x: 32, y: 32 },
    { id: "lyrics", size: "m", x: 384, y: 32 },
    { id: "weather", size: "m", x: 736, y: 32 },
    { id: "clock-face", size: "s", x: 384, y: 240, pluginId: "@someone/clock" },
    { id: "panel", size: "s", x: 736, y: 240, pluginId: "@someone/plain-notes" },
  ],
};

localStorage.clear();
localStorage.setItem(LOCALE_STORAGE_KEY, "zh-CN");
localStorage.setItem("fuyu-settings", JSON.stringify({ ...DEFAULT_SETTINGS, islandMotion: "none" }));
localStorage.setItem(DESKTOP_WIDGETS_STORAGE_KEY, JSON.stringify(SETTINGS));

mockIPC((command) => {
  switch (command) {
    case "get_plugin_host_connection":
      return { enabled: false, port: null, token: null, generation: 0 };
    case "list_plugin_views":
      return { views: [], status: [] };
    case "get_builtin_plugins":
      return ["calendar", "music"].map((id) => ({ id, kind: "builtin", enabled: false, background: [], config: {} }));
    case "list_desktop_widget_monitors":
      return [MONITOR];
    default:
      return null;
  }
}, { shouldMockEvents: true });
mockWindows("desktop-widgets", "main");
updatePluginNames([{ id: "@someone/clock", displayName: { "zh-CN": "翻页时钟", en: "Flip clock" } }]);

const { DesktopWidgetsApp } = await import("../../../src/desktop/ui/windows/desktop-widgets/DesktopWidgetsApp");

const stage = document.getElementById("stage")!;
const results = document.getElementById("results")!;
const messages: string[] = [];
function check(condition: unknown, label: string) {
  if (!condition) throw new Error(label);
  messages.push(`PASS ${label}`);
}
const card = (id: string) => stage.querySelector<HTMLElement>(`[data-instance='${id}']`);
const titleOf = (id: string) => card(id)?.querySelector(".desktop-widget-card__empty-title")?.textContent ?? "";
const mount = () =>
  createRoot(stage).render(
    <I18nProvider>
      <TodosGate>
        <DesktopWidgetsApp monitorKey={MONITOR.key} />
      </TodosGate>
    </I18nProvider>,
  );

async function checkNames(locale: string, names: Record<string, string>) {
  await act(async () => {
    localStorage.setItem(LOCALE_STORAGE_KEY, locale);
    window.dispatchEvent(new StorageEvent("storage", { key: LOCALE_STORAGE_KEY, newValue: locale }));
  });
  await until(() => SETTINGS.widgets.every(({ id }) => titleOf(id) !== ""));
  for (const [id, name] of Object.entries(names)) {
    const remove = card(id)?.querySelector("[data-action='remove']")?.getAttribute("aria-label") ?? "";
    check(titleOf(id).includes(name) && remove.includes(name), `${locale}：没加载的 ${id} 显示「${name}」（${titleOf(id)}）`);
  }
}

async function run() {
  try {
    await act(async () => { mount(); });
    await checkNames("zh-CN", { "month-calendar": "月历", lyrics: "歌词", weather: "天气", "clock-face": "翻页时钟", panel: "plain-notes" });
    await checkNames("en", { "month-calendar": "Month", lyrics: "Lyrics", weather: "Weather", "clock-face": "Flip clock", panel: "plain-notes" });
    await act(async () => { card("month-calendar")!.querySelector<HTMLButtonElement>("[data-action='remove']")!.click(); });
    const toast = await until(() => stage.querySelector(".desktop-widgets-toast__text"));
    check(!card("month-calendar") && toast?.textContent?.includes("“Month”"), "移除后的提示也用名字");
    await act(async () => { stage.querySelector<HTMLButtonElement>("[data-action='toast-dismiss']")!.click(); });
    await until(() => !stage.querySelector(".desktop-widgets-toast"));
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
