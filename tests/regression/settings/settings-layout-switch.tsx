import { act, StrictMode } from "react";
import { createRoot, type Root } from "react-dom/client";
import "../../../src/desktop/ui/styles/tokens.css";
import "../../../src/desktop/ui/styles/fonts.css";
import "../../../src/desktop/ui/styles/base.css";
import { SettingsWindow } from "../../../src/desktop/ui/windows/settings/SettingsWindow";
import { SETTINGS_LAYOUT_STORAGE_KEY } from "../../../src/desktop/ui/windows/settings/island-first/storage";
import { DEFAULT_SETTINGS } from "../../../src/desktop/ui/lib/settings/settings";
import { SETTINGS_FOCUS_STORAGE_KEY, requestSettingsFocus } from "../../../src/desktop/ui/windows/settings/storage";
import { I18nProvider, LOCALE_STORAGE_KEY } from "../../../src/desktop/ui/i18n";
import { mockBuiltinPlugins, settingsLayoutCalls } from "../shared/settingsMocks";
import { until } from "../shared/pollUntil";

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
localStorage.setItem("fuyu-settings", JSON.stringify(DEFAULT_SETTINGS));

const host = document.getElementById("root")!;
let root: Root = createRoot(host);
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
const click = async (selector: string) => {
  await act(async () => { element<HTMLElement>(selector).click(); });
  await wait(40);
};
const mount = async () => {
  await act(async () => { root.render(<StrictMode><I18nProvider><SettingsWindow /></I18nProvider></StrictMode>); });
  await wait(60);
};
const text = (selector: string) => (document.querySelector(selector)?.textContent ?? "").replace(/\s+/g, " ").trim();
const topTab = () => document.querySelector<HTMLElement>(".isf-bar__tab--active")?.dataset.topTab;
const sidePage = () => document.querySelector<HTMLElement>(".isf-side__item--active")?.dataset.page;
const subTab = () => document.querySelector<HTMLElement>(".isf-tabs .settings-tabs__tab--active")?.dataset.tab;
const title = () => text(".isf-detail .settings-page__title");
const stored = () => JSON.parse(localStorage.getItem("fuyu-settings") ?? "{}") as Record<string, unknown>;
const pluginOn = (id: string) => mockBuiltinPlugins().find((plugin) => plugin.id === id)?.enabled;
const lastLayoutCall = () => settingsLayoutCalls[settingsLayoutCalls.length - 1];
const dragsWindowAt = (x: number, y: number) => {
  const hit = document.elementFromPoint(x, y);
  for (let node = hit; node instanceof HTMLElement; node = node.parentElement) {
    const attr = node.getAttribute("data-tauri-drag-region");
    const role = node.getAttribute("role") ?? "";
    const clickable = /^(A|BUTTON|INPUT|SELECT|TEXTAREA|LABEL|SUMMARY)$/.test(node.tagName)
      || (node.hasAttribute("contenteditable") && node.getAttribute("contenteditable") !== "false")
      || (node.hasAttribute("tabindex") && node.getAttribute("tabindex") !== "-1")
      || /^(button|link|menuitem|tab|checkbox|radio|switch|option)$/.test(role);
    if (clickable && attr === null) return false;
    if (attr === null) continue;
    if (attr === "false") return false;
    if (attr === "deep") return true;
    if (attr === "" || attr === "true") return node === hit;
  }
  return false;
};
const openGeneral = () => click(".settings-sidebar__item[data-category='general']");
const chooseLayout = async (layout: string) => {
  if (document.querySelector(".settings-sidebar")) await openGeneral();
  await click(".layout-switch__button");
  check(document.querySelectorAll(".layout-switch__item[role='menuitemradio']").length === 2, "The layout menu lists the island-first and classic layouts");
  const hint = element(".layout-switch__caption").getBoundingClientRect();
  check(!dragsWindowAt((hint.left + hint.right) / 2, (hint.top + hint.bottom) / 2), "Open popovers under the top bar do not drag the window");
  await click(`.layout-switch__item[data-layout='${layout}']`);
};
const type = async (value: string) => {
  const input = element<HTMLInputElement>("input[data-settings-search]");
  const setter = Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, "value")!.set!;
  await act(async () => { setter.call(input, value); input.dispatchEvent(new Event("input", { bubbles: true })); });
};

try {
  await mount();
  check(document.querySelector(".settings-sidebar") && !document.querySelector(".isf"), "A fresh settings window opens in the classic sidebar layout");
  check(!document.querySelector(".settings-layout--enter") && lastLayoutCall()?.layout === "classic" && lastLayoutCall()?.animate === false, "Opening in the default layout sizes the window silently before showing it");
  check(!document.querySelector(".layout-switch"), "The classic layout keeps its page headers free of the layout menu");
  await openGeneral();
  check(await until(() => text(".editor-panel .layout-switch__button") === "经典侧栏"), "General has the layout menu, its button showing the layout in use");

  await click(".layout-switch__button");
  const menuItems = [...document.querySelectorAll<HTMLElement>(".layout-switch__item[role='menuitemradio']")];
  check(
    menuItems.length === 2
      && menuItems[0]?.dataset.layout === "classic"
      && Boolean(menuItems[0]?.querySelector("em"))
      && menuItems[1]?.dataset.layout === "island"
      && !menuItems[1]?.querySelector("em"),
    "The layout menu lists the classic sidebar first as default and island-first second",
  );
  const initialHint = element(".layout-switch__caption").getBoundingClientRect();
  check(!dragsWindowAt((initialHint.left + initialHint.right) / 2, (initialHint.top + initialHint.bottom) / 2), "Open popovers under the top bar do not drag the window");
  await click(".layout-switch__item[data-layout='island']");
  check(document.querySelector(".isf") && !document.querySelector(".settings-sidebar") && localStorage.getItem(SETTINGS_LAYOUT_STORAGE_KEY) === "island", "Choosing the island-first layout switches to it and remembers it");
  check(Boolean(document.querySelector(".isf--enter")) && lastLayoutCall()?.layout === "island" && lastLayoutCall()?.animate === true, "Switching to the island-first layout animates the window size and fades the incoming chrome");

  await act(async () => { root.unmount(); });
  root = createRoot(host);
  await mount();
  check(document.querySelector(".isf") && !document.querySelector(".settings-sidebar"), "The settings window opens in the remembered island-first layout");
  check(!document.querySelector(".isf--enter") && lastLayoutCall()?.layout === "island" && lastLayoutCall()?.animate === false, "Reopening in the remembered island-first layout sizes the window without replaying the switch animation");
  check(topTab() === "island" && title() === "收起的岛" && element(".isf-map__part[data-region='bar']").getAttribute("aria-pressed") === "true", "It starts on the island tab with the collapsed bar picked on the map");
  const bar = element(".isf-bar").getBoundingClientRect();
  const firstTabBox = element(".isf-bar__tab[data-top-tab='island']").getBoundingClientRect();
  const secondTabBox = element(".isf-bar__tab[data-top-tab='features']").getBoundingClientRect();
  const lastTabBox = element(".isf-bar__tab[data-top-tab='about']").getBoundingClientRect();
  const searchBox = element(".isf-search").getBoundingClientRect();
  const switchBox = element(".layout-switch").getBoundingClientRect();
  const barMidY = (bar.top + bar.bottom) / 2;
  check(
    dragsWindowAt((lastTabBox.right + searchBox.left) / 2, barMidY)
      && dragsWindowAt((firstTabBox.right + secondTabBox.left) / 2, barMidY)
      && dragsWindowAt((searchBox.right + switchBox.left) / 2, barMidY)
      && !dragsWindowAt((firstTabBox.left + firstTabBox.right) / 2, barMidY)
      && !dragsWindowAt((searchBox.left + searchBox.right) / 2, barMidY),
    "Empty space across the island-first top bar drags the window while tabs and controls stay clickable",
  );
  const stage = element(".settings-stage");
  const hadMac = stage.classList.contains("settings-stage--mac");
  stage.classList.add("settings-stage--mac");
  const macBar = element(".isf-bar").getBoundingClientRect();
  const macFirstTab = element(".isf-bar__tab[data-top-tab='island']").getBoundingClientRect();
  const macLead = macFirstTab.left - macBar.left;
  const macTabCenterY = (macFirstTab.top + macFirstTab.bottom) / 2 - macBar.top;
  if (!hadMac) stage.classList.remove("settings-stage--mac");
  check(macLead >= 98 && macTabCenterY >= 28 && macTabCenterY <= 30, `On macOS the top bar leaves room past the traffic lights (lead=${macLead}, centerY=${macTabCenterY})`);

  await click(".isf-map__part[data-region='panel']");
  check(title() === "展开的面板" && element(".isf-map__item[data-region='panel']").classList.contains("isf-map__item--active"), "Clicking the panel on the map opens its settings and marks it in the list under the map");
  await click(".isf-map__item[data-region='look']");
  check(title() === "外观" && subTab() === "theme" && document.querySelector(".isf-tabs .settings-tabs__tab[data-tab='themeStyle']"), "Picking 外观 in the list shows its two pages as tabs");

  await click(".isf-bar__tab[data-top-tab='features']");
  check(topTab() === "features" && Boolean(document.querySelector(".isf-feature-nav")) && sidePage() === "todos" && subTab() === "todos" && title() === "待办", "The features tab opens directly into the persistent sidebar and first enabled feature");
  await click(".isf-feature-nav .isf-feature-nav__btn[data-page='calendar']");
  check(topTab() === "features" && sidePage() === "calendar" && title() === "日历", "Clicking a feature in the persistent sidebar switches its settings in place");
  await click(".isf-feature-alerts");
  check(topTab() === "notify" && sidePage() === "calendarAlerts", "The reminders pill in a feature header goes to its page under 通知");

  await click(".isf-bar__tab[data-top-tab='features']");
  check(topTab() === "features" && sidePage() === "calendar", "Returning to the features tab remembers the last opened feature");
  await click(".isf-side__all");
  check(topTab() === "features" && Boolean(document.querySelector(".isf-feature-nav")) && document.querySelectorAll(".isf-card[data-feature-page]").length >= 8, "All features opens the card overview while keeping the feature sidebar visible");
  const before = stored().rotateTodos;
  await click(".isf-card[data-feature-page='todos'] .isf-card__rows input[role='switch']");
  check(stored().rotateTodos === !before, "A quick switch on a card writes the same setting as the page");
  await click(".isf-card[data-feature-page='todos'] .isf-card__head input[role='switch']");
  check(pluginOn("todos") === false && element(".isf-card[data-feature-page='todos']").classList.contains("isf-card--off") && !document.querySelector(".isf-card[data-feature-page='todos'] .isf-card__rows"), "Turning a feature off on its card switches the built-in plugin off and hides its quick rows");
  await click(".isf-feature-nav__row[data-feature='todos'] .isf-mini-switch input[role='switch']");
  check(pluginOn("todos") === true, "Toggling the inline switch in the feature sidebar turns the plugin back on in place");
  check([...document.querySelectorAll(".isf-card__rows")].every((rows) => rows.children.length > 0), "No card shows an empty quick-row box");

  await click(".isf-card[data-feature-page='todos'] .isf-card__title-btn");
  check(topTab() === "features" && sidePage() === "todos" && subTab() === "todos" && title() === "待办", "Clicking a feature card opens its settings with tabs");

  await type("多任务流动");
  await wait(400);
  check(document.querySelectorAll(".isf-search__hit").length > 0, "Searching lists matching settings");
  await click(".isf-search__hit");
  check(topTab() === "features" && sidePage() === "todos" && (element<HTMLInputElement>("input[data-settings-search]").value === ""), "Picking a search hit opens its page and clears the box");

  await act(async () => {
    requestSettingsFocus("savePath");
    window.dispatchEvent(new StorageEvent("storage", { key: SETTINGS_FOCUS_STORAGE_KEY, newValue: localStorage.getItem(SETTINGS_FOCUS_STORAGE_KEY) }));
  });
  await wait(60);
  check(topTab() === "features" && sidePage() === "todos" && subTab() === "todosArchive", "A link from the island lands on the right page and tab in this layout too");

  await click(".isf-bar__tab[data-top-tab='agents']");
  check(topTab() === "agents" && sidePage() === "aiServices", "Other tabs list their pages on the left, with AI services first under AI Agent");
  check(element(".isf-detail").dataset.pageWidth === "standard", "Form pages like AI services use the standard centered width tier");
  await click(".isf-bar__tab[data-top-tab='plugins']");
  await click(".isf-side__item[data-page='pluginMarket']");
  check(element(".isf-detail").dataset.pageWidth === "wide", "Gallery pages like the plugin market switch to the wide width tier");
  const headBox = element(".isf-detail__head").getBoundingClientRect();
  const panelStyle = getComputedStyle(element(".isf-panel"));
  const headStyle = getComputedStyle(element(".isf-detail__head"));
  check(
    Math.abs(parseFloat(headStyle.paddingLeft) - parseFloat(panelStyle.paddingLeft)) <= 1
      && Math.abs(parseFloat(headStyle.paddingRight) - parseFloat(panelStyle.paddingRight)) <= 1
      && headBox.width > 0,
    "The island-first detail header and panel share the same horizontal gutter alignment",
  );

  await chooseLayout("classic");
  check(document.querySelector(".settings-sidebar") && !document.querySelector(".isf") && localStorage.getItem(SETTINGS_LAYOUT_STORAGE_KEY) === "classic", "Choosing the classic layout switches to the sidebar and remembers it");
  check(element(".settings-content").dataset.pageWidth === "wide", "The classic layout applies the same page width tier to wide pages");
  check(Boolean(document.querySelector(".settings-layout--enter")) && lastLayoutCall()?.layout === "classic" && lastLayoutCall()?.animate === true, "Switching to the classic layout animates the window size and fades the incoming chrome");
  await act(async () => { root.unmount(); });
  root = createRoot(host);
  await mount();
  check(document.querySelector(".settings-sidebar") && !document.querySelector(".isf"), "The settings window opens in the remembered classic layout");
  check(!document.querySelector(".settings-layout--enter") && lastLayoutCall()?.layout === "classic" && lastLayoutCall()?.animate === false, "Reopening in the remembered classic layout sizes the window without replaying the switch animation");
  await chooseLayout("island");
  check(document.querySelector(".isf") && localStorage.getItem(SETTINGS_LAYOUT_STORAGE_KEY) === "island", "Switching back brings the island-first layout");
  check(Boolean(document.querySelector(".isf--enter")) && lastLayoutCall()?.layout === "island" && lastLayoutCall()?.animate === true, "Switching back to the island-first layout animates back to the larger window size");
  await click(".isf-bar__tab[data-top-tab='features']");
  await click(".isf-side__all");
  check(topTab() === "features" && document.querySelector(".isf-cards") && document.querySelector(".isf-feature-nav"), "The island-first layout works again after switching back");
  await Promise.all(host.getAnimations({ subtree: true }).map((animation) => animation.finished.catch(() => {})));

  document.getElementById("results")!.textContent = `${messages.join("\n")}\nALL PASS`;
  document.documentElement.dataset.testResult = "passed";
} catch (error) {
  document.getElementById("results")!.textContent = `${messages.join("\n")}\nFAIL ${error instanceof Error ? error.message : String(error)}`;
  document.documentElement.dataset.testResult = "failed";
  console.error(error);
}
