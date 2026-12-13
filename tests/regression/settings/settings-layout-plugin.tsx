import { act, StrictMode, useState } from "react";
import { createRoot, type Root } from "react-dom/client";
import "../../../src/desktop/ui/styles/tokens.css";
import "../../../src/desktop/ui/styles/fonts.css";
import "../../../src/desktop/ui/styles/base.css";
import { settingsLayouts, type SettingsLayoutProps } from "../../../src/desktop/ui/features/plugin-kernel/settingsSlots";
import { SlotError } from "@fuyu/plugin-base/client/slots";
import { SettingsWindow } from "../../../src/desktop/ui/windows/settings/SettingsWindow";
import { SETTINGS_LAYOUT_STORAGE_KEY } from "../../../src/desktop/ui/windows/settings/island-first/storage";
import { DEFAULT_SETTINGS } from "../../../src/desktop/ui/lib/settings/settings";
import { I18nProvider, LOCALE_STORAGE_KEY } from "../../../src/desktop/ui/i18n";
import { setMockPluginHostSafeMode, settingsLayoutCalls } from "../shared/settingsMocks";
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
const remount = async () => {
  await act(async () => { root.unmount(); });
  root = createRoot(host);
  await mount();
};
const lastLayoutCall = () => settingsLayoutCalls[settingsLayoutCalls.length - 1];

function CommandBarSampleLayout(props: SettingsLayoutProps) {
  const [query, setQuery] = useState("");
  const hits = query.trim() ? props.search(query).slice(0, 4) : [];
  const topCategories = props.categories.filter((item) => item.available && !item.hidden && !item.parent).slice(0, 8);
  const todosSwitch = props.featureSwitches.find((item) => item.id === "todos");

  return (
    <div className="cmd-layout" data-tauri-drag-region>
      <div className="cmd-layout__bar" data-tauri-drag-region>
        <span className="cmd-layout__brand">命令顶栏</span>
        <input
          className="cmd-layout__search"
          data-cmd-search
          value={query}
          placeholder="搜索设置项…"
          onChange={(event) => setQuery(event.currentTarget.value)}
        />
        {todosSwitch && (
          <button
            type="button"
            className="cmd-layout__tab"
            data-cmd-toggle-todos
            onClick={() => todosSwitch.toggle()}
          >
            {todosSwitch.label}: {todosSwitch.enabled ? "开" : "关"}
          </button>
        )}
        {props.titleAction}
        {props.layoutSwitch}
      </div>
      <div className="cmd-layout__tabs">
        {topCategories.map((item) => (
          <button
            key={item.id}
            type="button"
            data-cmd-tab={item.id}
            className={`cmd-layout__tab${item.id === props.activeCategory ? " cmd-layout__tab--active" : ""}`}
            onClick={() => props.onSelectCategory(item.id)}
          >
            {item.label}
          </button>
        ))}
      </div>
      <div className="cmd-layout__body">
        {hits.length > 0 && (
          <div className="cmd-layout__hits">
            {hits.map((hit) => (
              <button
                key={`${hit.page}:${hit.title}`}
                type="button"
                className="cmd-layout__hit"
                onClick={() => {
                  props.onFocusRow(hit.page, hit.title);
                  setQuery("");
                }}
              >
                {hit.pageLabel} · {hit.title}
              </button>
            ))}
          </div>
        )}
        <div className="cmd-layout__head">
          <h1>{props.pageTitle}</h1>
        </div>
        {props.children}
      </div>
    </div>
  );
}

function NoSwitchLayout(props: SettingsLayoutProps) {
  return <div className="bare-layout">{props.children}</div>;
}

function BrokenLayout(): null {
  throw new Error("boom from broken layout");
}

const cleanups: Array<() => void> = [];
const registerCommandLayout = () =>
  settingsLayouts.registry.add(
    "settings.layout/v1",
    {
      id: "command",
      title: { "zh-CN": "命令顶栏", en: "Command bar" },
      description: { "zh-CN": "顶部搜索栏 + 快捷标签的外部布局示例", en: "Top command search and quick tabs layout" },
      defaultSize: { width: 1040, height: 700 },
      initialCategory: "general",
      component: CommandBarSampleLayout,
    },
    "@example/command-layout",
    { external: true, experimental: ["settings.layout/v1"] },
  );

const openGeneral = () => click(".settings-sidebar__item[data-category='general']");

try {
  let rejectedExperimental = false;
  try {
    settingsLayouts.registry.add("settings.layout/v1", { id: "nope", component: CommandBarSampleLayout }, "@example/unlisted", { external: true });
  } catch (error) {
    rejectedExperimental = error instanceof SlotError && error.code === "forbidden";
  }
  check(rejectedExperimental, "External plugins without fuyu.experimental cannot register into settings.layout/v1");

  let protectedClassic = false;
  try {
    settingsLayouts.registry.add("settings.layout/v1", { id: "classic", component: CommandBarSampleLayout }, "@example/hijack", { external: true, experimental: ["settings.layout/v1"] });
  } catch (error) {
    protectedClassic = error instanceof SlotError && error.code === "forbidden";
  }
  check(protectedClassic, "Built-in classic layout is protected and cannot be replaced by external plugins");

  let unregisterCommand = registerCommandLayout();
  cleanups.push(() => unregisterCommand());
  cleanups.push(
    settingsLayouts.registry.add(
      "settings.layout/v1",
      { id: "bare", title: "无切换按钮布局", component: NoSwitchLayout },
      "@example/no-switch",
      { external: true, experimental: ["settings.layout/v1"] },
    ),
  );
  cleanups.push(
    settingsLayouts.registry.add(
      "settings.layout/v1",
      { id: "crash", title: "崩溃布局", component: BrokenLayout },
      "@example/broken",
      { external: true, experimental: ["settings.layout/v1"] },
    ),
  );

  await mount();
  check(document.querySelector(".settings-sidebar"), "Fresh settings window still opens in Classic sidebar by default");

  await openGeneral();
  check(await until(() => document.querySelector(".layout-switch__button")), "General shows the layout switch once its page has loaded");
  await click(".layout-switch__button");
  const items = [...document.querySelectorAll<HTMLElement>(".layout-switch__item[role='menuitemradio']")];
  check(items.some((item) => item.dataset.layout === "@example/command-layout:command"), "External layout appears in the LayoutSwitch menu");
  await click(".layout-switch__item[data-layout='@example/command-layout:command']");
  check(
    Boolean(document.querySelector(".cmd-layout"))
      && localStorage.getItem(SETTINGS_LAYOUT_STORAGE_KEY) === "@example/command-layout:command"
      && lastLayoutCall()?.layout === "@example/command-layout:command"
      && lastLayoutCall()?.defaultSize?.width === 1040
      && lastLayoutCall()?.defaultSize?.height === 700,
    "Switching to an external layout renders it, persists its namespaced id, and forwards defaultSize to Rust",
  );
  check(!document.querySelector(".settings-layout-escape-switch"), "External layouts that render layoutSwitch do not trigger the fallback floating switch");

  const searchInput = element<HTMLInputElement>("input[data-cmd-search]");
  const setter = Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, "value")!.set!;
  await act(async () => {
    setter.call(searchInput, "透明");
    searchInput.dispatchEvent(new Event("input", { bubbles: true }));
  });
  await wait(80);
  check(document.querySelectorAll(".cmd-layout__hit").length > 0, "External layout receives working host search(query) hits with synonym matching");
  await click(".cmd-layout__hit");
  check(element(".cmd-layout__head h1").textContent?.trim() !== "", "Clicking a search hit navigates the settings page via onFocusRow");

  await click(".layout-switch__button");
  await click(".layout-switch__item[data-layout='@example/no-switch:bare']");
  await wait(80);
  check(Boolean(document.querySelector(".bare-layout")) && Boolean(document.querySelector(".settings-layout-escape-switch .layout-switch__button")), "An external layout that omits layoutSwitch automatically gets the host fallback switch");

  await act(async () => {
    window.dispatchEvent(new KeyboardEvent("keydown", { key: "L", ctrlKey: true, shiftKey: true, bubbles: true }));
  });
  await wait(60);
  check(
    Boolean(document.querySelector(".settings-sidebar"))
      && localStorage.getItem(SETTINGS_LAYOUT_STORAGE_KEY) === "classic"
      && Boolean(document.querySelector(".settings-layout-guard--info")),
    "Ctrl/Cmd+Shift+L immediately escapes back to Classic sidebar and shows a status banner",
  );

  const originalError = console.error;
  console.error = () => undefined;
  try {
    await openGeneral();
    check(await until(() => document.querySelector(".layout-switch__button")), "General shows the layout switch again after returning to the classic layout");
    await click(".layout-switch__button");
    await click(".layout-switch__item[data-layout='@example/broken:crash']");
    await wait(80);
  } finally {
    console.error = originalError;
  }
  check(
    Boolean(document.querySelector(".settings-sidebar"))
      && Boolean(document.querySelector(".settings-layout-guard--error"))
      && (document.querySelector(".settings-layout-guard--error")?.textContent ?? "").includes("@example/broken"),
    "A crashing external layout is caught by SettingsLayoutBoundary, falls back to Classic, and displays the recovery banner",
  );

  localStorage.setItem(SETTINGS_LAYOUT_STORAGE_KEY, "@example/command-layout:command");
  unregisterCommand();
  await act(async () => { root.unmount(); });
  root = createRoot(host);
  await act(async () => { root.render(<StrictMode><I18nProvider><SettingsWindow /></I18nProvider></StrictMode>); });
  await wait(40);
  check(!document.querySelector(".settings-sidebar") && !document.querySelector(".cmd-layout"), "Cold start waits briefly for a remembered external layout instead of flashing Classic immediately");
  await wait(340);
  check(
    Boolean(document.querySelector(".settings-sidebar")) && localStorage.getItem(SETTINGS_LAYOUT_STORAGE_KEY) === "@example/command-layout:command",
    "After the 300ms timeout it falls back to Classic without wiping the remembered preference",
  );
  await act(async () => {
    unregisterCommand = registerCommandLayout();
  });
  await wait(80);
  check(Boolean(document.querySelector(".cmd-layout")), "When the external layout finishes loading later, the window transitions into it");

  setMockPluginHostSafeMode({ mode: "manual", reason: null });
  await remount();
  await wait(60);
  check(Boolean(document.querySelector(".settings-sidebar")) && !document.querySelector(".cmd-layout"), "Safe mode forces built-in Classic layout even when an external layout is registered and remembered");
  await openGeneral();
  check(await until(() => document.querySelector(".layout-switch__button")), "General shows the layout switch in safe mode");
  await click(".layout-switch__button");
  check(!document.querySelector(".layout-switch__item[data-layout='@example/command-layout:command']"), "Safe mode hides external layouts from the LayoutSwitch menu");

  setMockPluginHostSafeMode(null);
  await remount();
  await wait(60);
  check(Boolean(document.querySelector(".cmd-layout")), "Leaving safe mode restores the remembered external layout cleanly");
  await Promise.all(host.getAnimations({ subtree: true }).map((animation) => animation.finished.catch(() => {})));

  document.getElementById("results")!.textContent = `${messages.join("\n")}\nALL PASS`;
  document.documentElement.dataset.testResult = "passed";
} catch (error) {
  document.getElementById("results")!.textContent = `${messages.join("\n")}\nFAIL ${error instanceof Error ? error.message : String(error)}`;
  document.documentElement.dataset.testResult = "failed";
  console.error(error);
}
