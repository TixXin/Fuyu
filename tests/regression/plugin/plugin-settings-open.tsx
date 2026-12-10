import { act, StrictMode } from "react";
import { createRoot } from "react-dom/client";
import { createLoader, createSlots } from "@fuyu/plugin-base/client";
import "../../../src/desktop/ui/styles/tokens.css";
import "../../../src/desktop/ui/styles/fonts.css";
import "../../../src/desktop/ui/styles/base.css";
import "../../../src/desktop/ui/windows/settings/SettingsWindow.css";
import { configCalls, HOST, NORMAL } from "./pluginPageMocks";
import { I18nProvider } from "../../../src/desktop/ui/i18n";
import type { PluginHostConnector } from "../../../src/desktop/ui/windows/settings/usePluginHostStatus";

const { openPluginSettings, setPluginSettingsOpener } = await import("../../../src/desktop/ui/features/plugin-kernel/settingsOpener");
const { openPluginSettingsWindow } = await import("../../../src/desktop/ui/windows/settings/api");
const { SETTINGS_FOCUS_STORAGE_KEY, takeFocusRequest } = await import("../../../src/desktop/ui/windows/settings/storage");
const { requestPluginDetail } = await import("../../../src/desktop/ui/windows/settings/pluginPageHandoff");
const { PluginsSettingsPage } = await import("../../../src/desktop/ui/windows/settings/PluginsSettingsPage");

const internals = (window as unknown as { __TAURI_INTERNALS__: { invoke: (command: string, ...rest: unknown[]) => Promise<unknown> } }).__TAURI_INTERNALS__;
const invoked: string[] = [];
const invoke = internals.invoke;
internals.invoke = (command, ...rest) => {
  invoked.push(command);
  return invoke(command, ...rest);
};
setPluginSettingsOpener(openPluginSettingsWindow);

const messages: string[] = [];
const check = (condition: unknown, message: string) => {
  if (!condition) throw new Error(message);
  messages.push(`PASS ${message}`);
};
const settle = (ms = 80) => act(async () => { await new Promise((resolve) => setTimeout(resolve, ms)); });
const stage = document.getElementById("stage")!;
const results = document.getElementById("results")!;

const openers = new Map<string, (...args: unknown[]) => Promise<void>>();
const modules: Record<string, unknown> = {
  "weather/island.js": { default: (ctx: { settings: { open: (...args: unknown[]) => Promise<void> } }) => void openers.set("@fuyu/weather", (...args) => ctx.settings.open(...args)) },
  "clock/island.js": { default: (ctx: { settings: { open: (...args: unknown[]) => Promise<void> } }) => void openers.set("@someone/clock", (...args) => ctx.settings.open(...args)) },
};
const loader = createLoader({
  registry: createSlots({}),
  base: "http://fuyu-plugin.localhost",
  openSettings: openPluginSettings,
  importModule: async (url) => modules[new URL(url).pathname.slice(1)],
  checkFile: async () => undefined,
});
const entry = (plugin: string, path: string) => ({ id: `${plugin}#island`, plugin, window: "island", path, version: "1" });

const settingsWindowReopened = () => {
  const request = takeFocusRequest();
  if (request?.plugin) requestPluginDetail(request.plugin, "settings");
  return request;
};

const connect: PluginHostConnector = (handlers) => {
  const timer = setTimeout(() => {
    handlers.onSnapshot?.({ plugins: NORMAL, host: HOST }, { seq: 1, fresh: true });
    handlers.onState?.("open");
  }, 0);
  return { close: () => clearTimeout(timer) };
};
const dialog = () => document.querySelector<HTMLElement>("[data-plugin-detail]");
const selectedTab = () => dialog()?.querySelector("[role='tab'][aria-selected='true']")?.getAttribute("data-tab");

try {
  await loader.sync([entry("@fuyu/weather", "weather/island.js"), entry("@someone/clock", "clock/island.js")]);
  check(openers.size === 2, "Both plugins load with ctx.settings in their window code");

  localStorage.removeItem(SETTINGS_FOCUS_STORAGE_KEY);
  await openers.get("@fuyu/weather")!("@someone/clock");
  const stored = JSON.parse(localStorage.getItem(SETTINGS_FOCUS_STORAGE_KEY) ?? "null") as { section?: string; plugin?: string } | null;
  check(invoked.includes("open_settings_window"), "ctx.settings.open() on the island opens the settings window");
  check(stored?.section === "pluginsV3" && stored.plugin === "@fuyu/weather", "and asks for the plugin page of the caller, even when it passes another plugin's id");

  const first = settingsWindowReopened();
  check(first?.section === "pluginsV3" && first.plugin === "@fuyu/weather", "The settings window reads the request once");
  check(takeFocusRequest() === null, "and the request is gone after it is read");

  await act(async () => {
    createRoot(stage).render(
      <StrictMode>
        <I18nProvider>
          <PluginsSettingsPage connect={connect} onOpenPage={() => undefined} />
        </I18nProvider>
      </StrictMode>,
    );
  });
  await settle(200);
  check(dialog()?.dataset.pluginDetail === "@fuyu/weather" && selectedTab() === "settings", "The plugin page opens the caller's detail dialog on its settings tab");
  check(dialog()?.querySelector("[data-schema-field='autoRefresh']"), "showing the plugin's own settings form");

  const autoRefreshSwitch = dialog()?.querySelector<HTMLInputElement>("[data-schema-field='autoRefresh'] input[role='switch']");
  check(Boolean(autoRefreshSwitch) && autoRefreshSwitch!.checked === true, "Auto refresh switch starts checked from defaults");
  await act(async () => { autoRefreshSwitch!.click(); });
  await settle();
  check(
    autoRefreshSwitch!.checked === false && configCalls.includes('set:@fuyu/weather:{"autoRefresh":false}'),
    "Toggling the plugin setting switch updates the UI and sends pluginConfigV1.set",
  );
  const resetButton = [...(dialog()?.querySelectorAll<HTMLButtonElement>("button") ?? [])].find((btn) => btn.textContent?.includes("恢复默认") || btn.textContent?.includes("Reset"));
  check(Boolean(resetButton), "Modified plugin settings expose a reset-to-defaults button");
  await act(async () => { resetButton!.click(); });
  await settle();
  check(
    dialog()?.querySelector<HTMLInputElement>("[data-schema-field='autoRefresh'] input[role='switch']")?.checked === true
      && configCalls.includes("reset:@fuyu/weather"),
    "Resetting plugin settings restores defaults via pluginConfigV1.reset",
  );

  await act(async () => { dialog()?.querySelector<HTMLElement>("[data-tab='commands']")?.click(); });
  await settle();
  check(selectedTab() === "commands" && Boolean(dialog()?.textContent?.includes("刷新天气")), "Switching to the commands tab renders the plugin's registered commands");
  await openers.get("@fuyu/weather")!();
  await act(async () => { settingsWindowReopened(); });
  await settle();
  check(dialog()?.dataset.pluginDetail === "@fuyu/weather" && selectedTab() === "settings", "Calling it again while the dialog is on another tab goes back to the settings tab");

  await openers.get("@someone/clock")!();
  await act(async () => { settingsWindowReopened(); });
  await settle();
  check(dialog()?.dataset.pluginDetail === "@someone/clock" && selectedTab() === "settings", "With the plugin page already open, another plugin's call switches to that plugin's settings tab");

  const closeButton = dialog()?.querySelector<HTMLButtonElement>("button[aria-label='关闭'], button[aria-label='Close']");
  check(Boolean(closeButton), "The plugin detail dialog exposes a close button");
  await act(async () => { closeButton!.click(); });
  await settle();
  check(!dialog(), "Clicking close dismisses the plugin detail dialog");

  await openers.get("@fuyu/weather")!();
  await act(async () => { settingsWindowReopened(); });
  await settle();
  check(dialog()?.dataset.pluginDetail === "@fuyu/weather" && selectedTab() === "settings", "Reopening from the island brings back the weather plugin's settings dialog for the snapshot");

  results.textContent = messages.join("\n");
  document.documentElement.dataset.testResult = "passed";
} catch (error) {
  results.textContent = [...messages, `FAIL ${error instanceof Error ? error.message : String(error)}`].join("\n");
  document.documentElement.dataset.testResult = "failed";
}
