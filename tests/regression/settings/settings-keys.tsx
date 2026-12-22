import { act, StrictMode, useState } from "react";
import { createRoot } from "react-dom/client";
import { mockIPC, mockWindows } from "@tauri-apps/api/mocks";
import "../../../src/desktop/ui/styles/tokens.css";
import { I18nProvider, TRANSLATIONS } from "../../../src/desktop/ui/i18n";
import { SettingsInfoHint } from "../../../src/desktop/ui/components/settings/SettingsInfoHint";
import { SettingsInlineConfirm } from "../../../src/desktop/ui/components/settings/SettingsInlineConfirm";
import { DEFAULT_SETTINGS } from "../../../src/desktop/ui/lib/settings/settings";
import { useSettingPresets } from "../../../src/desktop/ui/lib/settings/useSettingPresets";
import { restoreBackup } from "../../../src/desktop/ui/lib/settings-backup/storage";
import type { SyncStatus } from "../../../src/desktop/ui/features/sync/api";
import { SyncSettingsPage } from "../../../src/desktop/ui/features/sync/SyncSettingsPage";
import { DEFAULT_SYNC_STATUS } from "../../../src/desktop/ui/features/sync/syncState";
import { HomeSearch } from "../../../src/desktop/ui/windows/settings/home/HomeSearch";
import type { SettingsCategory } from "../../../src/desktop/ui/windows/settings/categories";
import { SearchBox } from "../../../src/desktop/ui/windows/settings/island-first/SearchBox";
import { PresetSettingsSection } from "../../../src/desktop/ui/windows/settings/sections/PresetSettingsSection";
import { SettingsSidebar } from "../../../src/desktop/ui/windows/settings/SettingsSidebar";
import "../../../src/desktop/ui/windows/settings/slots/categories";
import { useSettingsWindowKeys } from "../../../src/desktop/ui/windows/settings/useSettingsWindowKeys";
import { useOnboardingKeyboard } from "../../../src/desktop/ui/windows/onboarding/useOnboardingShell";

const PRESETS_KEY = "fuyu-setting-presets";
Object.assign(globalThis, { IS_REACT_ACT_ENVIRONMENT: true, isTauri: true });
const saved = new Map(Object.entries(localStorage).filter(([key]) => key.startsWith("fuyu-")));
for (const key of saved.keys()) localStorage.removeItem(key);
localStorage.setItem("fuyu-locale", "zh-CN");
window.addEventListener("beforeunload", () => {
  for (const key of Object.keys(localStorage).filter((name) => name.startsWith("fuyu-"))) localStorage.removeItem(key);
  for (const [key, value] of saved) localStorage.setItem(key, value);
});

let closes = 0;
mockWindows("settings");
const lanStatus: SyncStatus = { ...DEFAULT_SYNC_STATUS, backend: "lan", phase: "idle" };
const syncSaves: { command: string; args: Record<string, unknown> }[] = [];
mockIPC((command, payload) => {
  if (command === "get_sync_status") return lanStatus;
  if (command === "get_sync_lan_state") return { running: true, port: 47321, announced: true, shortId: "ABCD-1234", peers: [], nearby: [], pairing: null, clipPush: false };
  if (command === "set_sync_config" || command === "set_sync_lan") {
    syncSaves.push({ command, args: payload as Record<string, unknown> });
    return command === "set_sync_lan" ? lanStatus : { ...lanStatus, backend: "off", phase: "off" };
  }
  if (command === "plugin:window|close") closes += 1;
  if (command === "get_platform_support") return { os: "windows", unsupported: [], devBuild: false };
  return null;
}, { shouldMockEvents: true });

const messages: string[] = [];
const failures: string[] = [];
const check = (condition: unknown, message: string) => {
  if (condition) messages.push(`PASS ${message}`);
  else failures.push(`FAIL ${message}`);
};
const host = document.getElementById("host")!;
const root = createRoot(host);
let mounts = 0;
const mount = (node: React.ReactNode) =>
  act(async () => root.render(<StrictMode><I18nProvider><div key={++mounts}>{node}</div></I18nProvider></StrictMode>));
const settle = () => act(async () => { await new Promise((resolve) => setTimeout(resolve, 40)); });
const until = async (ready: () => unknown, label: string) => {
  for (let i = 0; i < 80; i += 1) {
    if (ready()) return;
    await settle();
  }
  throw new Error(`timed out waiting for ${label}`);
};
const find = <T extends HTMLElement = HTMLElement>(selector: string) => {
  const found = host.querySelector<T>(selector);
  if (!found) throw new Error(`Missing ${selector}`);
  return found;
};
const press = async (target: EventTarget, key: string, composing: KeyboardEventInit = {}) => {
  await act(async () => { target.dispatchEvent(new KeyboardEvent("keydown", { key, bubbles: true, cancelable: true, ...composing })); });
  await settle();
};
const type = (input: HTMLInputElement, value: string) =>
  act(async () => {
    Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, "value")!.set!.call(input, value);
    input.dispatchEvent(new Event("input", { bubbles: true }));
  });
const COMPOSING = [{ isComposing: true }, { keyCode: 229 }];

function Window() {
  useSettingsWindowKeys();
  return (
    <>
      <SettingsInlineConfirm onConfirm={() => undefined}>删除</SettingsInlineConfirm>
      <SettingsInfoHint content="说明" />
    </>
  );
}

let opened: SettingsCategory[] = [];
function Sidebar() {
  const [category, setCategory] = useState<SettingsCategory>("general");
  return <SettingsSidebar category={category} onCategoryChange={(next) => { opened.push(next); setCategory(next); }} />;
}

function Home() {
  const [query, setQuery] = useState("");
  return <HomeSearch query={query} settings={DEFAULT_SETTINGS} onQueryChange={setQuery} onChange={() => undefined} onOpenPage={() => undefined} onOpenRow={() => undefined} />;
}

function Presets() {
  return <PresetSettingsSection {...useSettingPresets(DEFAULT_SETTINGS, () => undefined)} />;
}

let guideClosed = 0;
function Guide() {
  useOnboardingKeyboard({ qrZoomed: false, onCloseQr: () => undefined, onCloseGuide: () => { guideClosed += 1; }, onForward: () => undefined, onBackward: () => undefined });
  return <input />;
}

const storedPreset = (id: string, name: string) => ({ id, name, settings: DEFAULT_SETTINGS, createdAt: 1, isDefault: false });
const storedNames = () => (JSON.parse(localStorage.getItem(PRESETS_KEY) ?? "[]") as { name: string }[]).map((preset) => preset.name);
const nameButton = (name: string) => [...host.querySelectorAll<HTMLButtonElement>(".preset-name-button")].find((button) => button.textContent === name);

try {
  await mount(<Window />);
  find(".settings-link-button").focus();
  await act(async () => { find(".settings-link-button").click(); });
  await press(document.activeElement ?? document.body, "Escape");
  check(!host.querySelector(".settings-inline-confirm") && closes === 0, "Escape cancels an inline confirm and leaves the settings window open");
  check(document.activeElement?.textContent === "删除", "Cancelling gives the focus back to the button that asked");
  closes = 0;
  await act(async () => { find(".settings-link-button").click(); });
  (document.activeElement as HTMLElement).blur();
  check(document.activeElement === document.body && host.querySelector(".settings-inline-confirm"), "Losing the focus to the page keeps the inline confirm open");
  await press(document.body, "Escape");
  check(!host.querySelector(".settings-inline-confirm") && closes === 0, "Escape with the focus on the page cancels only the inline confirm");
  closes = 0;
  await act(async () => { find(".settings-info-hint__trigger").click(); });
  await press(find(".settings-info-hint__trigger"), "Escape");
  check(!document.querySelector(".settings-info-hint__popover") && closes === 0, "Escape closes a pinned hint and leaves the settings window open");
  closes = 0;
  await press(document.body, "Escape");
  check(closes === 1, "With nothing open, Escape still closes the settings window");

  await mount(<Sidebar />);
  const sideSearch = find<HTMLInputElement>(".settings-sidebar__search input");
  await type(sideSearch, "剪贴");
  await until(() => host.querySelectorAll(".settings-sidebar__item[data-category]").length === 1, "the sidebar matches");
  for (const composing of COMPOSING) {
    await press(sideSearch, "Enter", composing);
    await press(sideSearch, "Escape", composing);
  }
  check(opened.length === 0 && sideSearch.value === "剪贴", "Sidebar search: Enter and Escape that belong to the input method neither open a page nor clear the search");
  await press(sideSearch, "Enter");
  check(opened.join() === "clipboard", "Sidebar search: a plain Enter still opens the best match");

  opened = [];
  await mount(<SearchBox available={() => true} onOpen={(page) => opened.push(page)} />);
  const boxSearch = find<HTMLInputElement>("input[data-settings-search]");
  await type(boxSearch, "剪贴");
  await until(() => host.querySelector(".isf-search__hit"), "the search box matches");
  for (const composing of COMPOSING) await press(boxSearch, "Enter", composing);
  check(opened.length === 0 && boxSearch.value === "剪贴", "Search box: Enter that picks a word in the input method opens nothing");

  await mount(<Home />);
  const homeSearch = find<HTMLInputElement>("input[data-home-search]");
  homeSearch.focus();
  await type(homeSearch, "剪贴");
  await until(() => host.querySelector(".home-results__page"), "the home matches");
  for (const composing of COMPOSING) await press(homeSearch, "ArrowDown", composing);
  check(document.activeElement === homeSearch, "Home search: arrow keys that move through input method candidates leave the focus in the box");
  await press(homeSearch, "ArrowDown");
  check(document.activeElement !== homeSearch && find(".home-results").contains(document.activeElement), "Home search: a plain arrow key still moves to the results");

  await mount(<Guide />);
  for (const composing of COMPOSING) await press(find("input"), "Escape", composing);
  check(guideClosed === 0, "Welcome guide: Escape that cancels a composition does not close the guide");
  await press(find("input"), "Escape");
  check(guideClosed === 1, "Welcome guide: a plain Escape still closes it");

  localStorage.setItem(PRESETS_KEY, JSON.stringify([storedPreset("a", "我的预设")]));
  await mount(<Presets />);
  await act(async () => { nameButton("我的预设")!.click(); });
  const rename = find<HTMLInputElement>(".preset-name-input");
  await type(rename, "xin");
  for (const composing of COMPOSING) await press(rename, "Enter", composing);
  check(host.contains(rename) && storedNames().includes("我的预设"), "Renaming a preset: Enter that picks a word does not save the half-typed name");
  await press(rename, "Enter");
  check(storedNames().includes("xin"), "Renaming a preset: a plain Enter saves it");

  localStorage.setItem(PRESETS_KEY, JSON.stringify([{ name: "没有编号的旧预设", settings: DEFAULT_SETTINGS }]));
  await mount(<Presets />);
  await act(async () => { nameButton("没有编号的旧预设")!.click(); });
  await type(find<HTMLInputElement>(".preset-name-input"), "xin");
  await press(find(".preset-name-input"), "Enter");
  check(storedNames().includes("xin") && !storedNames().includes("没有编号的旧预设"), "A preset stored without an id can still be renamed");

  const openLegacy = async () => {
    localStorage.setItem(PRESETS_KEY, JSON.stringify([storedPreset("stored-2", "别的预设"), { name: "没有编号的旧预设", settings: DEFAULT_SETTINGS }]));
    await mount(<Presets />);
    await act(async () => { nameButton("没有编号的旧预设")!.click(); });
    await type(find<HTMLInputElement>(".preset-name-input"), "xin");
    await press(find(".preset-name-input"), "Enter");
    return (JSON.parse(localStorage.getItem(PRESETS_KEY)!) as { id: string; name: string }[]).find((preset) => preset.name === "xin")!.id;
  };
  const firstDevice = await openLegacy();
  check(storedNames().includes("别的预设"), "Renaming a preset stored without an id leaves the other presets alone");
  check(firstDevice !== await openLegacy(), "Two computers give a preset stored without an id different ids, so sync keeps both");
  localStorage.setItem(PRESETS_KEY, JSON.stringify([storedPreset("a", "xin")]));
  await mount(<Presets />);

  await act(async () => { restoreBackup({ [PRESETS_KEY]: JSON.stringify([storedPreset("b", "另一台电脑的预设"), storedPreset("a", "xin")]) }); });
  await settle();
  check(nameButton("另一台电脑的预设"), "Presets written by sync or a restore show up while the settings window is open");
  if (!nameButton("xin")) throw new Error("the first preset is gone");
  await act(async () => { nameButton("xin")!.click(); });
  await type(find<HTMLInputElement>(".preset-name-input"), "改过名");
  await press(find(".preset-name-input"), "Enter");
  check(storedNames().includes("另一台电脑的预设") && storedNames().includes("改过名"), "Renaming one afterwards keeps the presets that sync brought in");

  const zh = TRANSLATIONS["zh-CN"].sync;
  const toggle = async (selector: string, title: string) => {
    await mount(<SyncSettingsPage />);
    await until(() => host.querySelector(selector), "the sync page");
    syncSaves.length = 0;
    await act(async () => { [...host.querySelectorAll<HTMLElement>(selector)].find((item) => item.textContent?.includes(title))!.querySelector("input")!.click(); });
    await settle();
    return syncSaves;
  };
  const category = await toggle(".sync-tile", zh.categories.items.clipFavorites.title);
  check(category.map((call) => call.command).join() === "set_sync_lan" && (category[0].args.categories as string[]).includes("clipFavorites") && host.querySelector(".sync-tile"),
    "Changing what to sync over the local network keeps the local network link on");
  const optional = await toggle(".settings-advanced .settings-row", zh.optional.items.collapsedItems.title);
  check(optional.map((call) => call.command).join() === "set_sync_lan" && (optional[0].args.optionalGroups as string[]).includes("collapsedItems"),
    "Changing an optional item over the local network does too");
  await mount(null);
} catch (error) {
  failures.push(`FAIL ${error instanceof Error ? error.message : String(error)}`);
}
document.documentElement.dataset.testResult = failures.length === 0 ? "passed" : "failed";
document.getElementById("results")!.textContent = [...messages, ...failures].join("\n");
