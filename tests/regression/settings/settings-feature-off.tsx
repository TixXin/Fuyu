import { act, StrictMode } from "react";
import { createRoot } from "react-dom/client";
import { invoke } from "@tauri-apps/api/core";
import "../../../src/desktop/ui/styles/tokens.css";
import "../../../src/desktop/ui/styles/fonts.css";
import "../../../src/desktop/ui/styles/base.css";
import { SettingsWindow } from "../../../src/desktop/ui/windows/settings/SettingsWindow";
import { saveSettingsLayout } from "../../../src/desktop/ui/windows/settings/island-first/storage";
import { unfoldSettingsSidebar } from "./unfoldSidebar";
import { DEFAULT_SETTINGS } from "../../../src/desktop/ui/lib/settings/settings";
import { FEATURE_PAGES, type SettingsCategory } from "../../../src/desktop/ui/windows/settings/categories";
import { isSearchIndexLoaded } from "../../../src/desktop/ui/windows/settings/searchEntries";
import { SETTINGS_FOCUS_STORAGE_KEY, requestSettingsFocus } from "../../../src/desktop/ui/windows/settings/storage";
import { I18nProvider, LOCALE_STORAGE_KEY } from "../../../src/desktop/ui/i18n";
import { mockBuiltinPlugins } from "../shared/settingsMocks";
import { until } from "../shared/pollUntil";
import { openSettingsPageId, settingsPageSteps } from "./settingsPageSteps";
import { checkReadLanguages } from "./settings-read-languages";
import { checkReasoningEffort } from "./settings-reasoning-effort";
import { checkProviderModelFetch } from "./settings-provider-models";

Object.assign(globalThis, { isTauri: true, IS_REACT_ACT_ENVIRONMENT: true });
const original = new Map(Object.entries(localStorage).filter(([key]) => key.startsWith("fuyu-")));
window.addEventListener("beforeunload", () => {
  for (const key of Object.keys(localStorage).filter((key) => key.startsWith("fuyu-"))) {
    if (!original.has(key)) localStorage.removeItem(key);
  }
  for (const [key, value] of original) localStorage.setItem(key, value);
});
for (const key of Object.keys(localStorage).filter((key) => key.startsWith("fuyu-"))) localStorage.removeItem(key);
localStorage.setItem(LOCALE_STORAGE_KEY, "zh-CN");
localStorage.setItem("fuyu-save-directory", "");
localStorage.setItem("fuyu-qq-notification-access-requested", "true");
localStorage.setItem("fuyu-voice-input", JSON.stringify({ enabled: true }));
const FLAGS = ["todoEnabled", "calendarEnabled", "musicEnabled", "translationEnabled", "shelfEnabled", "screenshotEnabled", "agentStatusEnabled"] as const;
localStorage.setItem("fuyu-settings", JSON.stringify({ ...DEFAULT_SETTINGS, ...Object.fromEntries(FLAGS.map((flag) => [flag, true])) }));

saveSettingsLayout("classic");
const root = createRoot(document.getElementById("root")!);
const messages: string[] = [];
const check = (condition: unknown, message: string) => {
  if (!condition) throw new Error(message);
  messages.push(`PASS ${message}`);
};
const wait = (ms: number) => act(() => new Promise<void>((resolve) => setTimeout(resolve, ms)));
const element = <T extends HTMLElement>(selector: string) => {
  const found = document.querySelector<T>(selector);
  if (!found) throw new Error(`Missing ${selector}`);
  return found;
};
const click = (selector: string) => act(async () => { element<HTMLElement>(selector).click(); });
const listed = () => [...document.querySelectorAll<HTMLElement>(".settings-sidebar__item[data-category]")].map((item) => item.dataset.category!);
const active = () => document.querySelector<HTMLElement>(".settings-sidebar__item--active")?.dataset.category;
const tabs = () => [...document.querySelectorAll<HTMLElement>(".settings-tabs__tab")].map((tab) => tab.dataset.tab!);
const pageShown = () => until(() => document.querySelector(".editor-panel")?.firstElementChild);
const openPage = async (page: SettingsCategory) => {
  for (const step of settingsPageSteps(page)) if (await until(() => document.querySelector(step))) await click(step);
  await pageShown();
};
const overviewSwitch = (feature: string) => `.settings-overview__feature[data-feature='${feature}'] input[role='switch']`;
const stored = () => JSON.parse(localStorage.getItem("fuyu-settings") ?? "{}") as Record<string, unknown>;
const pluginOn = (id: string) => mockBuiltinPlugins().find((plugin) => plugin.id === id)?.enabled;
const search = () => element<HTMLInputElement>(".settings-sidebar__search input");
const type = async (value: string) => {
  const setter = Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, "value")!.set!;
  await act(async () => { setter.call(search(), value); search().dispatchEvent(new Event("input", { bubbles: true })); });
};
const offPage = (feature: string) => document.querySelector(`.feature-off[data-feature='${feature}']`);

try {
  await act(async () => { root.render(<StrictMode><I18nProvider><SettingsWindow /></I18nProvider></StrictMode>); });
  await wait(60);
  await unfoldSettingsSidebar();

  const withHeader: string[] = [];
  for (const page of Object.values(FEATURE_PAGES).flat()) {
    await openPage(page);
    check(openSettingsPageId() === page && (await pageShown()), `The ${page} page opens and renders`);
    if (document.querySelector(".feature-header, .feature-off")) withHeader.push(page);
  }
  check(withHeader.length === 0, `No page of a feature that is on spends its top on a card repeating the feature's name${withHeader.length ? ` (${withHeader.join(", ")})` : ""}`);
  await openPage("screenshot");
  await checkReadLanguages(check);
  await openPage("agents");
  check(!document.querySelector(".feature-off"), "The agents page starts enabled");

  await openPage("overview");
  await click(overviewSwitch("todos"));
  check(pluginOn("todos") === false && stored().todoEnabled === true && !listed().includes("todos"), "Turning todos off in the overview switches the built-in plugin off without mirroring to fuyu-settings and leaves it out of the sidebar");

  await act(async () => {
    requestSettingsFocus("savePath");
    window.dispatchEvent(new StorageEvent("storage", { key: SETTINGS_FOCUS_STORAGE_KEY, newValue: localStorage.getItem(SETTINGS_FOCUS_STORAGE_KEY) }));
  });
  await wait(40);
  check(active() === "todos" && offPage("todos") && document.querySelector(".feature-off .feature-header"), "A link from the island to a feature that is off opens its page as the off page");
  check(!document.querySelector(".editor-panel .settings-group__card"), "The off page shows none of the feature's settings");
  check(Boolean(document.querySelector(".feature-off__enable")) && element(".feature-off").textContent!.includes("概览"), "The off page offers direct enable and a link to the overview");
  await click(".feature-off__enable");
  await wait(40);
  check(pluginOn("todos") === true && !offPage("todos") && Boolean(document.querySelector(".editor-panel .settings-group__card")), "Enable right on the off page turns the feature on and reveals its settings");
  await openPage("overview");
  await click(overviewSwitch("todos"));
  await act(async () => {
    requestSettingsFocus("savePath");
    window.dispatchEvent(new StorageEvent("storage", { key: SETTINGS_FOCUS_STORAGE_KEY, newValue: localStorage.getItem(SETTINGS_FOCUS_STORAGE_KEY) }));
  });
  await wait(40);
  await click(".feature-off__actions .settings-link-button");
  check(active() === "overview" && document.querySelector(overviewSwitch("todos")), "Go to overview opens the overview");

  await click(overviewSwitch("agents"));
  check(pluginOn("agents") === false && !listed().includes("agents"), "Turning AI Agent off leaves it out of the sidebar");
  await type("音效");
  await click(".settings-sidebar__hit--tab[data-tab='sounds']");
  await wait(40);
  check(offPage("agents") && active() === "noticeCenter" && tabs().join() === "noticeCenter,sounds", "Search opens a tab of a feature that is off as the off page; the feature's other tabs stay away");

  await type("");
  await openPage("overview");
  await click(overviewSwitch("voiceInput"));
  const voice = () => JSON.parse(localStorage.getItem("fuyu-voice-input") ?? "{}") as Record<string, unknown>;
  check(pluginOn("voice-input") === false && voice().enabled === false && typeof voice().shortcut === "string", "Voice input keeps its own setting: turning it off in the overview keeps its shortcut");
  await click(overviewSwitch("voiceInput"));
  check(pluginOn("voice-input") === true && voice().enabled === true, "Turning voice input back on keeps it again");
  await click(overviewSwitch("agents"));
  await click(overviewSwitch("todos"));
  check(pluginOn("agents") === true && pluginOn("todos") === true && listed().includes("agents") && listed().includes("todos"), "Turning them back on lists them again");
  await openPage("sounds");
  check(!document.querySelector(".feature-off") && document.querySelector(".editor-panel .settings-group__card"), "A feature turned back on shows its settings again");
  await openPage("generalApi");
  await click(".settings-status-card input[role='switch']");
  await wait(40);
  check(pluginOn("local-api") === false && openSettingsPageId() === "generalApi" && tabs().includes("generalApi") && Boolean(document.querySelector(".settings-status-card--off input[role='switch']")), "Turning local-api off keeps its own page open, with the top master switch off");
  await openPage("general");
  check(tabs().includes("generalApi") && !document.querySelector(".settings-sidebar__more"), "Local API stays a tab of General while it is off");
  await openPage("generalApi");
  check(document.querySelectorAll(".editor-panel .settings-group__title").length === 0 && !document.querySelector(".settings-disabled-area"), "While local-api is off, its page shows only the card that turns it on");
  await click(".settings-status-card input[role='switch']");
  await wait(40);
  check(pluginOn("local-api") === true && document.querySelectorAll(".editor-panel .settings-group__title").length > 0 && Boolean(document.querySelector(".settings-status-card--ok input[role='switch']")), "Turning local-api back on brings its options back");

  await openPage("generalSync");
  check(!offPage("generalSync") && Boolean(document.querySelector(".editor-panel .settings-group__card")), "The sync page starts enabled with its settings");
  await act(async () => { await invoke("set_builtin_plugin_enabled", { id: "sync", enabled: false }); });
  await wait(40);
  check(pluginOn("sync") === false && Boolean(offPage("generalSync")) && !document.querySelector(".editor-panel .settings-group__card"), "Turning sync off shows the unified FeatureOffPage on generalSync");
  await type("端到端加密");
  await until(() => isSearchIndexLoaded());
  await wait(40);
  check(!document.querySelector(".settings-sidebar__hit[data-page='generalSync']"), "While sync is off, its setting rows are excluded from search results");
  await type("");
  await click(".feature-off__enable");
  await wait(40);
  check(pluginOn("sync") === true && !offPage("generalSync") && Boolean(document.querySelector(".editor-panel .settings-group__card")), "Enabling sync from the off page restores the sync settings");
  await type("端到端加密");
  await until(() => document.querySelector(".settings-sidebar__hit[data-page='generalSync']"));
  check(Boolean(document.querySelector(".settings-sidebar__hit[data-page='generalSync']")), "After re-enabling sync, its setting rows return to search results");
  await type("");

  await openPage("agents");
  const tabButtons = [...document.querySelectorAll<HTMLButtonElement>(".settings-tabs__tab[role='tab']")];
  check(tabButtons.length >= 2 && tabButtons[0].getAttribute("aria-selected") === "true", "Settings tabs expose role=tab and aria-selected");
  await act(async () => {
    tabButtons[0].focus();
    tabButtons[0].dispatchEvent(new KeyboardEvent("keydown", { key: "End", bubbles: true }));
  });
  await wait(40);
  const lastTab = document.querySelector<HTMLButtonElement>(`.settings-tabs__tab[data-tab='${tabButtons[tabButtons.length - 1].dataset.tab}']`);
  check(lastTab?.getAttribute("aria-selected") === "true" && document.activeElement === lastTab, "End key moves focus and selection to the last settings tab");
  await act(async () => {
    lastTab?.dispatchEvent(new KeyboardEvent("keydown", { key: "Home", bubbles: true }));
  });
  await wait(40);
  const firstTab = document.querySelector<HTMLButtonElement>(`.settings-tabs__tab[data-tab='${tabButtons[0].dataset.tab}']`);
  check(firstTab?.getAttribute("aria-selected") === "true" && document.activeElement === firstTab, "Home key returns focus and selection to the first settings tab");

  await openPage("overview");
  await click(overviewSwitch("translation"));
  check(pluginOn("translation") === false && listed().includes("translation") && listed().includes("aiServices"), "Turning translation off leaves AI services in the sidebar, and its item stays for voice input");
  localStorage.setItem("fuyu-translation-settings", JSON.stringify({ provider: "deepseek" }));
  await openPage("aiServices");
  check(
    !offPage("translation")
      && !document.querySelector(".settings-disabled-area--disabled")
      && [...document.querySelectorAll(".editor-panel .settings-group__title")].map((title) => title.textContent).join("|") === "默认服务|按用途指定|用到 AI 的功能|MCP 服务器"
      && !element(".editor-panel").textContent!.includes("快捷翻译关着"),
    "With translation off, the AI services page stays fully usable with default service controls and AI feature switches",
  );
  await checkReasoningEffort(check);
  await checkProviderModelFetch(check);
  await openPage("overview");
  await click(overviewSwitch("translation"));
  await wait(40);
  check(pluginOn("translation") === true && listed().includes("translation"), "Turning translation back on keeps its item");
  await openPage("todos");
  check(!document.querySelector(".feature-off, .feature-header") && document.querySelector(".editor-panel .settings-group__card"), "The todos page is back with its settings");

  document.getElementById("results")!.textContent = `${messages.join("\n")}\nALL PASS`;
  document.documentElement.dataset.testResult = "passed";
} catch (error) {
  document.getElementById("results")!.textContent = `${messages.join("\n")}\nFAIL ${error instanceof Error ? error.message : String(error)}`;
  document.documentElement.dataset.testResult = "failed";
  console.error(error);
}
