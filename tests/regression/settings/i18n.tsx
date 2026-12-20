import { act, StrictMode, useState } from "react";
import { createRoot } from "react-dom/client";
import { mockIPC, mockWindows } from "@tauri-apps/api/mocks";
import "../../../src/desktop/ui/styles/tokens.css";
import { IslandApp } from "../../../src/desktop/ui/windows/island/IslandApp";
import { TranslationWindow } from "../../../src/desktop/ui/windows/translation/TranslationWindow";
import { SettingsWindow } from "../../../src/desktop/ui/windows/settings/SettingsWindow";
import { ensureSettingsBuiltins } from "../../../src/desktop/ui/windows/settings/slots/featureSettings";
import { saveSettingsLayout } from "../../../src/desktop/ui/windows/settings/island-first/storage";
import { I18nProvider, LOCALE_STORAGE_KEY, preloadI18n, TRANSLATIONS, useLocale } from "../../../src/desktop/ui/i18n";

const query = new URLSearchParams(location.search);
const automated = query.has("test");
const translation = query.has("translation");
Object.assign(globalThis, { isTauri: true, IS_REACT_ACT_ENVIRONMENT: automated });
const original = new Map(Object.entries(localStorage).filter(([key]) => key.startsWith("fuyu-")));
const restore = () => {
  for (const key of Object.keys(localStorage).filter(key => key.startsWith("fuyu-"))) {
    if (!original.has(key)) localStorage.removeItem(key);
  }
  for (const [key, value] of original) localStorage.setItem(key, value);
};
window.addEventListener("beforeunload", restore);
saveSettingsLayout("classic");

const now = new Date();
const date = `${now.getFullYear()}-${String(now.getMonth() + 1).padStart(2, "0")}-${String(now.getDate()).padStart(2, "0")}`;
if (!translation) {
  if (automated || localStorage.getItem(LOCALE_STORAGE_KEY) === null) localStorage.setItem(LOCALE_STORAGE_KEY, "zh-CN");
  localStorage.setItem("fuyu-current-date", date);
  localStorage.setItem("fuyu-todos", JSON.stringify([{ id: "i18n-task", title: "保留用户任务 Привет", completed: false, createdAt: now.getTime() }]));
  localStorage.setItem("fuyu-daily-note", "用户的中文笔记");
  localStorage.setItem("fuyu-archives", JSON.stringify([
    { date: "2026-10-21", todos: [], dailyNote: "历史笔记", savedAt: now.getTime(), savedToDisk: false },
    { date: "2026-10-20", todos: [], dailyNote: "", savedAt: now.getTime(), savedToDisk: false },
  ]));
  localStorage.setItem("fuyu-save-directory", "");
  localStorage.setItem("fuyu-qq-notification-access-requested", "true");
}
let revision = 0;
let reads = 0;
let clipboardText = "用户复制的文本";
let v2MigrationIslandPending = false;
const commands: string[] = [];
const translateCalls: Array<{ text: string; direction: string }> = [];
const copiedTranslations: string[] = [];
let translationHidden = 0;
mockIPC((command, payload) => {
  commands.push(command);
  const args = (payload ?? {}) as Record<string, unknown>;
  switch (command) {
    case "get_launch_at_startup": return false;
    case "get_default_todo_save_directory": return "";
    case "get_clipboard_history": return { settings: { enabled: true, captureImages: true, maxItems: 100, shortcut: "Ctrl+X", shortcutEnabled: true }, items: [] };
    case "list_agent_sessions": return [];
    case "get_agent_status": return { codex: { phase: "idle", updatedAt: 0 }, claudeCode: { phase: "idle", updatedAt: 0 }, updatedAt: 0, statusPath: "" };
    case "get_media_state": return { available: false, audioActive: false, audioPeak: 0, playbackStatus: "unavailable", title: null, artist: null, album: null, thumbnail: null, positionMs: 0, durationMs: 0, canSeek: false, canNext: false, canPrevious: false, shuffleActive: null, canShuffle: false, repeatMode: "unknown", canRepeat: false, volume: -1, sourceApp: null, activeSessionId: null, sessions: [], updatedAt: 0 };
    case "get_audio_level": return { active: false, peak: 0, updatedAt: 0 };
    case "get_foreground_fullscreen": return { active: false, onIslandMonitor: false };
    case "set_island_interaction": return "disabled";
    case "get_qq_notification_state": return { revision: ++revision, enabled: true, status: "listening", items: [], error: null };
    case "set_wechat_expose_ui": case "set_wechat_hide_taskbar_button": return { revision: ++revision, enabled: true, status: "listening", pending: false, lastAttentionAt: null, error: null };
    case "get_qq_mail_state": return [{ revision: ++revision, email: "test@qq.com", configured: true, enabled: true, syncing: false, status: "connected", unreadCount: 1, items: [{ id: "mail:1", uid: 1, sender: "原始发件人", subject: "保留邮件主题", receivedAt: now.getTime(), unread: true }], lastSyncedAt: now.getTime(), error: null }];
    case "read_qq_mail": ++reads; return { id: args.messageId, content: "<script>removed</script>", contentType: "text/html" };
    case "has_translation_secret": return true;
    case "set_translation_shortcut": return args.shortcut;
    case "read_translation_clipboard": return clipboardText;
    case "translate_text": {
      const text = String(args.text ?? "");
      const direction = String(args.direction ?? "auto");
      translateCalls.push({ text, direction });
      if (text === "fail-me") return Promise.reject({ code: "translation.status", args: { service: "DeepSeek", status: 500 }, message: "HTTP 500" });
      return direction === "en-zh" ? "你好，浮屿" : "Hello, Fuyu";
    }
    case "copy_translation_result": copiedTranslations.push(String(args.text ?? "")); return null;
    case "hide_translation_window": translationHidden += 1; return null;
    case "get_v2_plugin_migration": return {
      official: [{ v2Id: "dev.focusd.weather", v3Id: "@fuyu/weather", title: { "zh-CN": "天气", en: "Weather" }, enabledInV2: true, configMigrated: true, installedInV3: false, registeredInYml: false }],
      other: [],
      islandPending: v2MigrationIslandPending,
      settingsPending: false,
    };
    case "plugin:window|is_visible": return true;
    default: return null;
  }
}, { shouldMockEvents: true });
mockWindows(translation ? "translation" : "main");

let changeLocale: ReturnType<typeof useLocale>["setLocale"];
let toggleExtraUi: (next: { settings: boolean }) => void;
function Fixture() {
  const { setLocale } = useLocale();
  const [extra, setExtra] = useState({ settings: !automated });
  toggleExtraUi = setExtra;
  changeLocale = setLocale;
  return translation ? (
    <TranslationWindow />
  ) : (
    <>
      <IslandApp />
      {extra.settings && <SettingsWindow />}
    </>
  );
}
let root: ReturnType<typeof createRoot> | null = null;
const mount = () => {
  root ??= createRoot(document.getElementById("root")!);
  root.render(<StrictMode><I18nProvider><Fixture /></I18nProvider></StrictMode>);
};
const messages: string[] = [];
const check = (condition: unknown, message: string) => {
  if (!condition) throw new Error(message);
  messages.push(`PASS ${message}`);
};
const click = async (selector: string) => {
  const element = document.querySelector<HTMLButtonElement>(selector);
  if (!element) throw new Error(`Missing ${selector}`);
  await act(async () => { element.click(); });
};
const waitFor = async <T,>(read: () => T | null | false | undefined, label: string, timeoutMs = 8000): Promise<T> => {
  const deadline = Date.now() + timeoutMs;
  while (Date.now() < deadline) {
    const found = read();
    if (found) return found;
    await act(async () => {
      await new Promise((resolve) => setTimeout(resolve, 50));
    });
  }
  const found = read();
  if (found) return found;
  throw new Error(`Timed out waiting for ${label}`);
};
const waitForSelector = (selector: string, timeoutMs = 8000) =>
  waitFor(() => document.querySelector(selector), `selector ${selector}`, timeoutMs);
const LANGUAGE_TRIGGER = [TRANSLATIONS["zh-CN"], TRANSLATIONS.en]
  .map((text) => `.settings-select .select-control__trigger[aria-label='${text.settings.language.label}']`)
  .join(", ");
const switchTo = async (locale: string) => {
  await click(LANGUAGE_TRIGGER);
  const menu = document.querySelector(LANGUAGE_TRIGGER)?.closest(".select-control");
  const option = menu?.querySelector<HTMLElement>(`.select-control__option[data-value='${locale}']`);
  if (!option) throw new Error(`Missing language option ${locale}`);
  await act(async () => {
    option.click();
  });
  await waitFor(
    () => document.documentElement.lang === locale && localStorage.getItem(LOCALE_STORAGE_KEY) === locale,
    `locale switch to ${locale}`,
  );
};

if (!automated) mount();
else if (translation) {
  try {
    await preloadI18n("zh-CN", null);
    await act(async () => { mount(); });
    check(document.querySelector(".translation-window") !== null, "Translation window mounts for matrix audit");
    document.documentElement.dataset.testResult = "passed";
  } catch (error) {
    document.documentElement.dataset.testResult = "failed";
    messages.push(`FAIL ${String(error)}`);
    console.error(error);
  } finally {
    document.getElementById("results")!.textContent = messages.join("\n");
  }
} else {
  try {
    await preloadI18n("zh-CN", null);
    v2MigrationIslandPending = true;
    await act(async () => { mount(); });
    await act(async () => { toggleExtraUi({ settings: false }); });
    await waitForSelector(".first-hint__text");
    check(document.querySelector(".island") !== null, "Main island mounts with only core and onboarding i18n slices");
    check(document.querySelector(".first-hint__text")?.textContent?.includes("检测到 1 个旧版插件") === true, "Island old-plugin migration notice renders without settings slice");
    await click(".first-hint__action:last-child");
    v2MigrationIslandPending = false;
    await Promise.all([preloadI18n("zh-CN", "settings"), ensureSettingsBuiltins()]);
    await act(async () => { toggleExtraUi({ settings: true }); });
    await click(".island__open-button");
    await waitForSelector(LANGUAGE_TRIGGER);
    check(document.querySelector(LANGUAGE_TRIGGER)?.getAttribute("aria-label") === "界面语言", "Chinese language control is reachable");
    const dataKeys = ["fuyu-todos", "fuyu-daily-note", "fuyu-archives", "fuyu-settings", "fuyu-setting-presets"];
    const dataBefore = dataKeys.map(key => localStorage.getItem(key));
    const subscriptionsBefore = commands.filter(command => command === "get_qq_notification_state" || command === "set_wechat_expose_ui").length;
    await switchTo("en");
    check(document.documentElement.lang === "en" && localStorage.getItem(LOCALE_STORAGE_KEY) === "en", "Language changes immediately and persists");
    check(document.querySelector(".settings-sidebar")?.textContent?.includes("Notifications"), "Settings categories are translated");
    await click(".settings-sidebar__item[data-category='islandLayout']");
    await click(".settings-tabs__tab[data-tab='appearance']");
    await waitFor(() => document.querySelector(".editor-panel")?.textContent?.includes("Collapsed island scale"), "appearance page content", 8000).catch(() => {});
    check(document.querySelector(".editor-panel")?.textContent?.includes("Collapsed island scale"), "Current scale and font settings are translated");
    await click(".settings-sidebar__item[data-category='general']");
    check(dataKeys.every((key, index) => localStorage.getItem(key) === dataBefore[index]), "Switching keeps tasks, notes, settings, and custom presets unchanged");
    check(commands.filter(command => command === "get_qq_notification_state" || command === "set_wechat_expose_ui").length === subscriptionsBefore, "Switching does not reconnect notification receivers");
    await act(async () => { changeLocale!("constructor" as "en"); });
    check(document.documentElement.lang === "en", "Invalid locale cannot break the mounted interface");
    await click(".dot-button--todo");
    await waitForSelector(".todo-island-row__title");
    check(document.querySelector(".todo-island-row__title")?.textContent?.includes("保留用户任务 Привет"), "User task content stays as written");
    const archiveTab = [...document.querySelectorAll<HTMLButtonElement>(".todo-island__tab")].find((tab) => tab.textContent === "Archive");
    await act(async () => { archiveTab?.click(); });
    await waitFor(() => document.querySelectorAll(".todo-island__archive-preview").length >= 2, "todo archive previews");
    const archivePreviews = [...document.querySelectorAll(".todo-island__archive-preview")].map((node) => node.textContent);
    check(archivePreviews.join("|") === "历史笔记|No tasks were written down", "Archived user notes stay as written while empty states follow the selected language");
    check(document.querySelectorAll("[title]").length === 0, "No hover tooltips on the island");
    await click("button.island-message-button[aria-label^='Messages']");
    await waitForSelector(".feed-layout");
    check(document.querySelector(".feed-layout")?.getAttribute("aria-label") === "Three panes", "Messages page opens in three panes, in English");
    await click("button[aria-label='More actions']");
    const qqDetails = [...document.querySelectorAll<HTMLButtonElement>("[role='menuitem']")].find((item) => item.textContent === "QQ details and settings");
    await act(async () => { qqDetails?.click(); });
    check(document.querySelector(".qq-panel__empty")?.textContent?.includes("No messages"), "QQ panel uses English copy");
    await click(".message-sources button[aria-label='WeChat reminders']");
    check(document.querySelector(".qq-panel__empty")?.textContent?.includes("No reminders"), "WeChat panel uses English copy");
    await click(".message-sources button[aria-label='Mail']");
    check(document.querySelector(".qq-mail-list")?.textContent?.includes("保留邮件主题"), "Mail subjects stay as written");
    await click("button[data-mail-id='mail:1']");
    check(document.querySelector(".qq-mail-body")?.textContent?.includes("No text to display"), "Sanitized empty HTML mail has a translated fallback");
    await switchTo("zh-CN");
    check(document.documentElement.lang === "zh-CN" && reads === 1, "Switching back keeps mail requests stable");
    await act(async () => { localStorage.setItem(LOCALE_STORAGE_KEY, "en"); window.dispatchEvent(new StorageEvent("storage", { key: LOCALE_STORAGE_KEY, newValue: "en", storageArea: localStorage })); });
    check(document.documentElement.lang === "en", "The provider accepts language changes from another window");
    await act(async () => { root?.unmount(); });
    window.scrollTo(0, 0);
    clipboardText = "";
    const translationRoot = createRoot(document.getElementById("root")!);
    await act(async () => { translationRoot.render(<I18nProvider><TranslationWindow /></I18nProvider>); });
    await waitFor(() => document.activeElement === document.querySelector("#translation-input"), "translation input initial focus");
    await act(async () => {
      await new Promise<void>((resolve) => requestAnimationFrame(() => requestAnimationFrame(() => resolve())));
    });
    check(document.querySelector("h1")?.textContent === "Quick translation", "A fresh translation window loads the persisted language");
    await click(".translation-window__translate");
    check(document.querySelector("[role='alert']")?.textContent?.includes("Enter source text"), "Translation validation follows the interface language");
    const iconButtons = [...document.querySelectorAll<HTMLButtonElement>(".translation-window__actions button, .translation-window__copy")];
    check(iconButtons.length === 3 && iconButtons.every((btn) => Boolean(btn.getAttribute("aria-label"))), "Translation window icon buttons expose localized aria-labels");
    check(document.querySelectorAll(".translation-window select").length === 0, "Translation window uses custom language menus instead of native selects");
    const directionTrigger = document.querySelector<HTMLButtonElement>("#translation-direction")!;
    directionTrigger.focus();
    const tabOutsideInput = new KeyboardEvent("keydown", { key: "Tab", bubbles: true, cancelable: true });
    window.dispatchEvent(tabOutsideInput);
    check(!tabOutsideInput.defaultPrevented, "Tab navigation outside the translation input is not hijacked");

    const sourceMenu = await waitFor(() => {
      const open = document.querySelector<HTMLElement>(".row-menu[role='menu']");
      if (!open && !directionTrigger.disabled && directionTrigger.getAttribute("aria-expanded") !== "true") directionTrigger.click();
      return open;
    }, "translation source menu");
    const windowBox = document.querySelector(".translation-window")!.getBoundingClientRect();
    const sourceMenuBox = sourceMenu.getBoundingClientRect();
    check(
      sourceMenuBox.left >= windowBox.left - 0.5
        && sourceMenuBox.right <= windowBox.right + 0.5
        && sourceMenuBox.bottom <= windowBox.bottom + 0.5,
      "Translation window language list stays inside the window bounds",
    );
    const englishOption = sourceMenu.querySelector<HTMLButtonElement>("[data-menu-item='en']")!;
    await act(async () => { englishOption.click(); });
    const targetTrigger = document.querySelector<HTMLButtonElement>("#translation-target")!;
    check(
      targetTrigger.textContent?.includes("Chinese") === true
        && targetTrigger.getAttribute("aria-label")?.includes("Chinese") === true,
      "Changing translation source updates target language selection",
    );

    const hiddenBeforeMenuEsc = translationHidden;
    await act(async () => { targetTrigger.click(); });
    await waitFor(() => document.querySelector(".row-menu[role='menu']"), "translation target menu");
    await act(async () => {
      document.dispatchEvent(new KeyboardEvent("keydown", { key: "Escape", bubbles: true, cancelable: true }));
    });
    check(
      !document.querySelector(".row-menu[role='menu']")
        && document.activeElement === targetTrigger
        && translationHidden === hiddenBeforeMenuEsc,
      "Pressing Escape closes the language list without hiding the translation window",
    );

    const sourceInput = document.querySelector<HTMLTextAreaElement>("#translation-input")!;
    const setSourceText = async (value: string) => {
      await act(async () => {
        Object.getOwnPropertyDescriptor(HTMLTextAreaElement.prototype, "value")!.set!.call(sourceInput, value);
        sourceInput.dispatchEvent(new Event("input", { bubbles: true }));
      });
    };
    await setSourceText("Hello Fuyu");
    await click(".translation-window__translate");
    await waitFor(() => document.querySelector(".translation-window__result--filled")?.textContent === "你好，浮屿", "translation output");
    check(
      translateCalls.some((call) => call.text === "Hello Fuyu" && call.direction === "en-zh")
        && document.querySelector(".translation-window__result--filled")?.textContent === "你好，浮屿",
      "Submitting source text invokes translate_text with selected direction and renders output",
    );

    await click(".translation-window__copy");
    await waitFor(() => copiedTranslations.includes("你好，浮屿"), "copy translation result");
    check(
      copiedTranslations[copiedTranslations.length - 1] === "你好，浮屿"
        && document.querySelector(".translation-window__copy")?.textContent?.includes("Copied"),
      "Copy button writes translation output and shows copied feedback",
    );

    await click(".translation-window__icon-button");
    check(
      sourceInput.value === ""
        && !document.querySelector(".translation-window__result--filled")
        && document.querySelector<HTMLButtonElement>(".translation-window__copy")?.disabled === true,
      "Clear button resets source input and translation output and disables copy",
    );

    await setSourceText("fail-me");
    await act(async () => {
      sourceInput.dispatchEvent(new KeyboardEvent("keydown", { key: "Enter", bubbles: true, cancelable: true }));
    });
    await waitFor(() => document.querySelector("[role='alert']")?.textContent?.includes("500"), "translation error alert");
    check(document.querySelector("[role='alert']")?.textContent?.includes("500"), "Enter submits translation and surfaces engine failures as an alert");

    const hiddenBeforeEsc = translationHidden;
    await act(async () => {
      window.dispatchEvent(new KeyboardEvent("keydown", { key: "Escape", bubbles: true, cancelable: true }));
    });
    check(translationHidden === hiddenBeforeEsc + 1, "Pressing Escape closes the translation window");
    await act(async () => { translationRoot.unmount(); });
    document.documentElement.dataset.testResult = "passed";
  } catch (error) {
    document.documentElement.dataset.testResult = "failed";
    messages.push(`FAIL ${String(error)}`);
    console.error(error);
  } finally {
    restore();
    document.getElementById("results")!.textContent = messages.join("\n");
  }
}
