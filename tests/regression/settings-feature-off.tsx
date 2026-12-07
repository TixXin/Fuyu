import { act, StrictMode } from "react";
import { createRoot } from "react-dom/client";
import "../../src/styles/tokens.css";
import "../../src/styles/fonts.css";
import "../../src/styles/base.css";
import { SettingsWindow } from "../../src/windows/settings/SettingsWindow";
import { saveSettingsLayout } from "../../src/windows/settings/island-first/storage";
import { unfoldSettingsSidebar } from "./unfoldSidebar";
import { DEFAULT_SETTINGS } from "../../src/lib/settings/settings";
import { FEATURE_PAGES, entryOf, sidebarItemOf, type SettingsCategory } from "../../src/windows/settings/categories";
import { SETTINGS_FOCUS_STORAGE_KEY, requestSettingsFocus } from "../../src/windows/settings/storage";
import { I18nProvider, LOCALE_STORAGE_KEY } from "../../src/i18n";
import { mockBuiltinPlugins } from "./settingsMocks";
import { checkReadLanguages } from "./settings-read-languages";
import { checkReasoningEffort } from "./settings-reasoning-effort";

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
const openPage = async (page: SettingsCategory) => {
  await click(`.settings-sidebar__item[data-category='${sidebarItemOf(page)}']`);
  if (entryOf(page)) await click(`.settings-tabs__tab[data-tab='${page}']`);
  await wait(40);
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

  const withSwitch: string[] = [];
  for (const item of new Set(Object.values(FEATURE_PAGES).flat().map(sidebarItemOf))) {
    await click(`.settings-sidebar__item[data-category='${item}']`);
    for (const tab of tabs().length ? tabs() : [item]) {
      if (tab !== item) await click(`.settings-tabs__tab[data-tab='${tab}']`);
      await wait(40);
      if (document.querySelector(".feature-header input, .feature-off")) withSwitch.push(tab);
    }
  }
  check(withSwitch.length === 0, `No feature page has an on/off switch in its header${withSwitch.length ? ` (${withSwitch.join(", ")})` : ""}`);
  for (const page of ["todos", "calendar", "music", "translation", "clipboard", "shelf", "screenshot", "voiceInput"] as const) {
    await openPage(page);
    check(document.querySelector(".feature-header") && !document.querySelector(".feature-header--off"), `The ${page} page starts with its feature header`);
  }
  await openPage("screenshot");
  await checkReadLanguages(check);
  await openPage("agents");
  check(!document.querySelector(".feature-off") && !document.querySelector(".feature-header--off"), "The agents page starts enabled");

  await openPage("overview");
  await click(overviewSwitch("todos"));
  check(pluginOn("todos") === false && stored().todoEnabled === true && !listed().includes("todos"), "Turning todos off in the overview switches the built-in plugin off without mirroring to fuyu-settings and leaves it out of the sidebar");

  await act(async () => {
    requestSettingsFocus("savePath");
    window.dispatchEvent(new StorageEvent("storage", { key: SETTINGS_FOCUS_STORAGE_KEY, newValue: localStorage.getItem(SETTINGS_FOCUS_STORAGE_KEY) }));
  });
  await wait(40);
  check(active() === "todos" && offPage("todos") && document.querySelector(".feature-header--off"), "A link from the island to a feature that is off opens its page as the off page");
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
  check(offPage("agents") && tabs().length === 4, "Search opens a tab of a feature that is off as the off page, with its tabs still shown");
  await click(".settings-tabs__tab[data-tab='agentPush']");
  check(offPage("agents"), "Every tab of a feature that is off is the off page");

  await type("");
  await openPage("overview");
  await click(overviewSwitch("voiceInput"));
  const voice = () => JSON.parse(localStorage.getItem("fuyu-voice-input") ?? "{}") as Record<string, unknown>;
  check(pluginOn("voice-input") === false && voice().enabled === false && typeof voice().shortcut === "string" && !listed().includes("voiceInput"), "Voice input keeps its own setting: turning it off in the overview keeps its shortcut and leaves it out of the sidebar");
  await click(overviewSwitch("voiceInput"));
  check(pluginOn("voice-input") === true && voice().enabled === true && listed().includes("voiceInput"), "Turning voice input back on lists it again");
  await click(overviewSwitch("agents"));
  await click(overviewSwitch("todos"));
  check(pluginOn("agents") === true && pluginOn("todos") === true && listed().includes("agents") && listed().includes("todos"), "Turning them back on lists them again");
  await openPage("sounds");
  check(!document.querySelector(".feature-off") && document.querySelector(".editor-panel .settings-group__card"), "A feature turned back on shows its settings again");
  await openPage("generalApi");
  await click(".settings-status-card input[role='switch']");
  await wait(40);
  check(pluginOn("local-api") === false && active() === "generalApi" && tabs().length === 0 && Boolean(document.querySelector(".settings-status-card--off input[role='switch']")), "Turning local-api off keeps its own page open, with the top master switch off");
  await openPage("general");
  check(listed().includes("generalApi") && !tabs().includes("generalApi") && !document.querySelector(".settings-sidebar__more"), "Local API stays in the sidebar while it is off: the menu item does not follow the switch, and it is not a tab of General");
  await openPage("generalApi");
  const disabledArea = document.querySelector<HTMLElement>(".settings-disabled-area--disabled");
  const disabledControls = [...(disabledArea?.querySelectorAll<HTMLButtonElement | HTMLInputElement>("button, input") ?? [])];
  check(
    Boolean(disabledArea)
      && disabledArea?.getAttribute("aria-disabled") === "true"
      && [...document.querySelectorAll(".editor-panel .settings-group__title")].map((title) => title.textContent).join("|") === "连接与凭据|权限|开放的能力|试一下|给 AI 工具用（MCP）"
      && disabledControls.length > 0
      && disabledControls.every((control) => control.disabled),
    "While local-api is off, all options below remain visible in a grayed-out disabled area with every control disabled",
  );
  await click(".settings-status-card input[role='switch']");
  await wait(40);
  check(pluginOn("local-api") === true && !document.querySelector(".settings-disabled-area--disabled") && Boolean(document.querySelector(".settings-status-card--ok input[role='switch']")), "Turning local-api back on re-enables all options below");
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
  check(pluginOn("translation") === false && !listed().includes("translation") && listed().includes("aiServices"), "Turning translation off leaves AI services in the sidebar");
  await openPage("aiServices");
  const offSwitch = () => [...document.querySelectorAll<HTMLInputElement>(".editor-panel input[role='switch']")].find((input) => !input.closest(".settings-disabled-area"));
  check(
    !offPage("translation")
      && document.querySelector(".settings-disabled-area--disabled")?.getAttribute("aria-disabled") === "true"
      && [...document.querySelectorAll(".editor-panel .settings-group__title")].map((title) => title.textContent).join("|") === "用到 AI 的功能"
      && offSwitch()?.checked === false
      && element(".editor-panel").textContent!.includes("快捷翻译关着"),
    "With translation off, the AI services page still opens: a Quick translation is off card on top, the AI feature switches grayed out, and none of the service rows that need translation",
  );
  localStorage.setItem("fuyu-translation-settings", JSON.stringify({ provider: "deepseek" }));
  await act(async () => { offSwitch()!.click(); });
  await wait(40);
  check(pluginOn("translation") === true && !document.querySelector(".settings-disabled-area--disabled") && !offSwitch() && listed().includes("translation") && [...document.querySelectorAll(".editor-panel .settings-group__title")].map((title) => title.textContent).join("|") === "默认服务|用到 AI 的功能", "The card turns translation back on right there and brings back the service settings");
  await checkReasoningEffort(check);
  await openPage("todos");
  check(!document.querySelector(".feature-off") && document.querySelector(".feature-header") && !document.querySelector(".feature-header input"), "The todos page is back, still without a switch");

  document.getElementById("results")!.textContent = `${messages.join("\n")}\nALL PASS`;
  document.documentElement.dataset.testResult = "passed";
} catch (error) {
  document.getElementById("results")!.textContent = `${messages.join("\n")}\nFAIL ${error instanceof Error ? error.message : String(error)}`;
  document.documentElement.dataset.testResult = "failed";
  console.error(error);
}
