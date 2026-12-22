import { act, StrictMode } from "react";
import { createRoot } from "react-dom/client";
import { until } from "../shared/pollUntil";
import { unfoldSettingsSidebar } from "./unfoldSidebar";
import { openSettingsPageId, settingsPageSteps } from "./settingsPageSteps";
import "../../../src/desktop/ui/styles/tokens.css";
import "../../../src/desktop/ui/styles/fonts.css";
import "../../../src/desktop/ui/styles/base.css";
import { SettingsWindow } from "../../../src/desktop/ui/windows/settings/SettingsWindow";
import { saveSettingsLayout } from "../../../src/desktop/ui/windows/settings/island-first/storage";
import { DEFAULT_SETTINGS } from "../../../src/desktop/ui/lib/settings/settings";
import { featureOf, settingsCategories, settingsCategoryFor, sidebarItemOf, type SettingsCategory } from "../../../src/desktop/ui/windows/settings/categories";
import { I18nProvider, LOCALE_STORAGE_KEY } from "../../../src/desktop/ui/i18n";
import { checkAboutPlugins } from "./settings-about-plugins";
import { checkAboutHelp } from "./settings-about-help";
import { checkAiPurposeOverrides } from "./settings-ai-overrides";
import { checkGlassLooks } from "./settings-glass-looks";
import { checkIdleDimSettings } from "./settings-idle-dim";
import { checkPanelFadeSettings } from "./settings-panel-fade";
import { checkBehaviorAndPowerMode } from "./settings-power-mode";
import { checkGithubMirrors } from "./settings-github-mirrors";
import { checkLocalApiNotify } from "./settings-local-api";
import { checkMcpSetup } from "./settings-mcp";
import { checkNotchPreview } from "./settings-notch-preview";
import { checkCollapsedLanes } from "./settings-collapsed-lanes";
import { checkClipboardStorage } from "./settings-clipboard-storage";
import { checkCustomPanels, checkIslandLayout, checkIslandPages } from "./settings-island-layout";
import { checkAgentNoticeSettings } from "./settings-agent-notice";
import { checkAgentConfigDirs } from "./settings-agent-config-dirs";
import { checkClaudeGap } from "./settings-claude-gap";
import { checkUsageRingsRecovery } from "./settings-usage-rings";
import { checkNativeOsdSettings } from "./settings-native-osd";
import { checkCostBreakdown } from "./settings-cost-breakdown";
import { checkMessageNotice, checkMessageSources } from "./settings-im-sources";
import { checkThemeMarket } from "./settings-theme-market";
import { checkTopBarPlacement } from "./settings-top-bar";
import { checkDesktopWidgetsSettings } from "./settings-desktop-widgets";
import { checkSystemPermissions } from "./settings-permissions";
import { runOnyxSettingsRegression } from "./settings-onyx";
import { commandsV1 } from "@fuyu/plugin-services";
import { windowServices } from "../../../src/desktop/ui/features/plugin-kernel/services";
import { commands, mailCalls, REPLY_MARKER, replyMarkerCalls } from "../shared/settingsMocks";

const query = new URLSearchParams(location.search);
const automated = query.has("test");
Object.assign(globalThis, { isTauri: true, IS_REACT_ACT_ENVIRONMENT: automated || query.has("matrix") || query.get("skin") === "onyx" });
const original = new Map(Object.entries(localStorage).filter(([key]) => key.startsWith("fuyu-")));
const restore = () => {
  for (const key of Object.keys(localStorage).filter(key => key.startsWith("fuyu-"))) if (!original.has(key)) localStorage.removeItem(key);
  for (const [key, value] of original) localStorage.setItem(key, value);
};
window.addEventListener("beforeunload", restore);

localStorage.setItem(LOCALE_STORAGE_KEY, query.get("locale") === "en" ? "en" : "zh-CN");
if (automated) {
  localStorage.setItem("fuyu-settings", JSON.stringify({ opacity: 60, carryOverIncompleteTodos: false }));
  localStorage.removeItem("fuyu-agent-sounds");
} else localStorage.removeItem("fuyu-settings");
localStorage.setItem("fuyu-save-directory", "");
localStorage.setItem("fuyu-qq-notification-access-requested", "true");

const commandItems = [
  { pluginId: "dev.example.todo-sync", pluginName: { "zh-CN": "待办同步示例", en: "Todo sync example" }, id: "sync-now", title: { "zh-CN": "立即同步", en: "Sync now" }, defaultKeybinding: "Ctrl+Alt+S", keybinding: "Ctrl+Alt+S", active: true, conflicts: [] },
];
const commandKeybindingCalls: { plugin: string; command: string; keybinding: string | null }[] = [];
windowServices.provide(commandsV1, {
  list: () => ({ items: commandItems.map((item) => ({ ...item })) }),
  run: () => null,
  setKeybinding: (params) => {
    commandKeybindingCalls.push(params);
    return { items: commandItems.map((item) => ({ ...item, keybinding: params.keybinding === "" ? null : params.keybinding })) };
  },
  view: () => Promise.reject(new Error("no command views here")),
  action: () => Promise.reject(new Error("no command views here")),
  closeView: () => ({ closed: false }),
}, { owner: "settings-regression" });

saveSettingsLayout("classic");
const root = createRoot(document.getElementById("root")!);
const mount = () => root.render(<StrictMode><I18nProvider><SettingsWindow /></I18nProvider></StrictMode>);
const messages: string[] = [];
const check = (condition: unknown, message: string) => { if (!condition) throw new Error(message); messages.push(`PASS ${message}`); };
const element = <T extends HTMLElement>(selector: string) => { const found = document.querySelector<T>(selector); if (!found) throw new Error(`Missing ${selector}`); return found; };
const click = async (selector: string) => { const target = element<HTMLButtonElement>(selector); await act(async () => { target.click(); }); };
const type = async (input: HTMLInputElement, value: string) => {
  const setter = Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, "value")!.set!;
  await act(async () => { setter.call(input, value); input.dispatchEvent(new Event("input", { bubbles: true })); });
};
const texts = (selector: string) => [...document.querySelectorAll(selector)].map((found) => found.textContent ?? "").join("|");
const settingRow = (title: string) => [...document.querySelectorAll<HTMLElement>(".settings-row")].find((row) => row.querySelector(".settings-row__title")?.textContent === title);
const openPage = async (category: SettingsCategory) => {
  await unfoldSettingsSidebar(); for (const step of settingsPageSteps(category)) await until(() => document.querySelector(step), 8000).then(() => click(step));
  await until(() => document.querySelector(".editor-panel")?.querySelector(".settings-group, .settings-section, .plugin-page"), 8000);
};
const categories = () => [...document.querySelectorAll<HTMLElement>(".settings-sidebar__item[data-category]")].map(item => item.dataset.category!);

if (query.get("skin") === "onyx") {
  await runOnyxSettingsRegression(query, { mount, unfoldSidebar: unfoldSettingsSidebar, openPage, settingRow, check, restore, messages });
} else if (query.has("matrix")) {
  await act(async () => { mount(); }); await unfoldSettingsSidebar();
  await openPage(settingsCategoryFor(query.get("page") ?? "general") ?? "general");
  await until(() => Boolean(document.querySelector(".editor-panel")?.querySelector(".settings-group, .settings-section, .plugin-page")), 3000);
  document.documentElement.dataset.testResult = "passed";
} else if (!automated) {
  mount();
  const page = settingsCategoryFor(query.get("page") ?? "");
  const steps = page ? settingsPageSteps(page) : [];
  const openRequestedPage = () => {
    const step = document.querySelector<HTMLButtonElement>(steps[0]);
    if (step) { steps.shift(); step.click(); }
    if (steps.length > 0) setTimeout(openRequestedPage, 20);
  };
  if (page) openRequestedPage();
} else {
  try {
    await act(async () => { await Promise.all([import("../../../src/desktop/ui/features/agent-status/AgentRemoteHostsSettings"), import("../../../src/desktop/ui/features/updater/plugin/settings")]); mount(); });
    await unfoldSettingsSidebar();
    check(categories().length > 0, "The sidebar lists the settings pages");

    const pages = settingsCategories().filter((page) => !["screenshot", "voiceInput"].includes(featureOf(page) ?? ""));
    for (const category of pages) {
      await openPage(category as SettingsCategory);
      const item = element(`.settings-sidebar__item[data-category='${sidebarItemOf(category as SettingsCategory)}']`);
      const panel = element(".editor-panel");
      check(item.getAttribute("aria-current") === "page" && openSettingsPageId() === category,
        `${category}: the sidebar marks the entry the open page belongs to`);
      check((document.querySelector(".settings-page__crumb-back") ?? element(".settings-page__title")).textContent === item.textContent, `${category}: the page title, or the way back, matches the sidebar`);
      check(panel.querySelector(".settings-group, .settings-section, .plugin-page"), `${category}: the page has content`);
      check(panel.scrollWidth <= panel.clientWidth, `${category}: nothing overflows horizontally`);
    }

    await openPage("shortcuts");
    await act(async () => { await new Promise((resolve) => setTimeout(resolve, 50)); });
    const pluginRows = [...document.querySelectorAll<HTMLElement>(".shortcut-row")].filter((row) => row.textContent?.includes(" · "));
    const syncRow = pluginRows.find((row) => row.textContent?.includes("立即同步 · 待办同步示例"));
    const tokenRow = pluginRows.find((row) => row.textContent?.includes("重新生成令牌 · 本地接口"));
    check(syncRow?.querySelector(".shortcut-control__meta strong")?.textContent === "Ctrl+Alt+S" && !tokenRow, "Settings > Shortcuts lists the commands of third-party plugins that are on, with the manifest's shortcut; built-in ones are left out");
    await act(async () => { syncRow?.querySelector<HTMLButtonElement>("button[aria-label^='关闭这个快捷键']")?.click(); });
    await act(async () => { await new Promise((resolve) => setTimeout(resolve, 20)); });
    check(commandKeybindingCalls.length === 1 && commandKeybindingCalls[0].plugin === "dev.example.todo-sync" && commandKeybindingCalls[0].command === "sync-now" && commandKeybindingCalls[0].keybinding === "",
      "Turning a plugin shortcut off saves an empty shortcut for that command");
    const islandShortcutGroup = [...document.querySelectorAll<HTMLElement>(".settings-group")].find((group) => group.querySelector(".settings-group__title")?.textContent === "岛");
    const islandShortcutLabels = [...(islandShortcutGroup?.querySelectorAll(".shortcut-control__meta > span") ?? [])].map((span) => span.textContent ?? "").join("|");
    check(islandShortcutLabels === "展开 / 收起面板|切换岛的上下层", "Settings > Shortcuts lists both expand/collapse panel and island layer shortcuts under Island");
    const finder = element<HTMLButtonElement>("button[aria-label='按键查询']");
    await act(async () => { finder.click(); });
    await act(async () => { finder.dispatchEvent(new KeyboardEvent("keydown", { key: "t", ctrlKey: true, altKey: true, bubbles: true })); });
    check(element(".shortcut-finder__result").textContent?.startsWith("Ctrl+Alt+T 已用于「翻译选中文字」（翻译）"), "The key finder names the shortcut that uses the pressed keys and its page");
    await act(async () => { element<HTMLButtonElement>(".shortcut-finder__result .settings-link-button").click(); });
    const translationRows = texts(".settings-group__card > .shortcut-row .shortcut-control__meta span");
    check(element(".settings-page__title").textContent === "翻译与语音" && translationRows === "打开快捷翻译|翻译选中文字",
      "Its link opens the Translation page, where the same shortcuts are recorded in place");
    await act(async () => { [...document.querySelectorAll<HTMLButtonElement>(".settings-group__header .settings-link-button")].find((link) => link.textContent === "全部快捷键 ›")?.click(); });
    check(element(".settings-page__title").textContent === "快捷键", "A feature page's shortcut group links back to all shortcuts");
    await openPage("translation"); const aiLink = settingRow("翻译用的 AI 服务");
    check(!texts(".settings-group__title").includes("默认服务") && !settingRow("API 密钥") && Boolean(aiLink?.querySelector(".settings-link-button")), "The Translation page keeps only its own settings, with a row that points to AI services");
    await act(async () => { aiLink!.querySelector<HTMLButtonElement>(".settings-link-button")!.click(); }); check(element(".settings-page__title").textContent === "AI 服务" && texts(".settings-group__title") === "默认服务|按用途指定|用到 AI 的功能|MCP 服务器" && Boolean(settingRow("API 密钥")) && Boolean(settingRow("岛上快问")), "That row opens AI services, with the provider, model and key rows and the quick ask and selection switches");
    await checkBehaviorAndPowerMode(check, { openPage, texts, settingRow, element });
    await openPage("musicLyrics");
    const onlineSwitch = settingRow("在线查找歌词")?.querySelector<HTMLInputElement>("input");
    if (onlineSwitch && !onlineSwitch.checked) await act(async () => { onlineSwitch.click(); });
    const appleSwitch = () => settingRow("Apple Music 官方歌词")?.querySelector<HTMLInputElement>("input");
    check(appleSwitch()?.checked === false && !settingRow("Apple Music 令牌"), "Lyrics: Apple Music lyrics are off by default, without a token row");
    await act(async () => { appleSwitch()!.click(); await new Promise((resolve) => setTimeout(resolve, 20)); });
    check(Boolean(settingRow("Apple Music 令牌")?.textContent?.includes("还没有保存令牌")) && (JSON.parse(localStorage.getItem("fuyu-settings") ?? "{}") as { lyricsAppleMusic?: boolean }).lyricsAppleMusic === true,
      "Turning Apple Music lyrics on saves it and shows the token row, saying no token is saved and how to get one");
    await act(async () => { appleSwitch()!.click(); }); await openPage("shortcutsReference"); check(document.querySelectorAll(".shortcut-sheet .settings-group").length >= 2, "Shortcuts > Reference shows fixed keys in a two-column sheet");
    await openPage("timerAlerts"); check(texts(".settings-page__title") === "计时与休息" && texts(".settings-group__title") === "" && texts(".settings-row__title") === "到点响一声|休息提醒" && !document.querySelector(".break-reminder-row"), "Timer & breaks under Notifications has the timer's sound and break reminders"); await openPage("timer"); check(texts(".settings-page__title") === "计时器" && texts(".settings-row__title").startsWith("计时器页布局|"), "Timer is a page of its own with its layout, its shortcut and a link to its alerts");
    await openPage("behaviorAlerts"); check(texts(".settings-group__title") === "在岛上提示" && /^音量与亮度(\|隐藏 Windows 原生音量与亮度弹窗)?\|耳机与充电\|外设电量放到展开的面板\|外设电量显示在收起的岛上\|低电量提醒(\|低于多少时提醒)?\|大写锁定(\|提示方式\|关掉大写时也提示\|点角标关掉大写(\|输密码时一直提醒\|数字锁定也提示)?)?\|摄像头和麦克风使用提示$/.test(texts(".settings-row__title")), "Volume, native OSD toggle, headphones, peripheral low-battery, Caps Lock and camera alerts are one group on the System alerts tab"); await checkNativeOsdSettings(check);
    const lowBatterySwitch = () => settingRow("低电量提醒")?.querySelector<HTMLInputElement>("input[type=checkbox]");
    const lowBatterySlider = () => settingRow("低于多少时提醒")?.querySelector<HTMLInputElement>("input[type=range]");
    check(lowBatterySwitch()?.checked === true && lowBatterySlider()?.min === "5" && lowBatterySlider()?.max === "50" && lowBatterySlider()?.step === "5" && lowBatterySlider()?.value === "20", "Peripheral low-battery alert defaults to on with a 5-50% step-5 slider at 20%");
    await act(async () => { lowBatterySwitch()?.click(); });
    check(!settingRow("低于多少时提醒"), "Turning off peripheral low-battery alert hides the threshold slider");
    await act(async () => { lowBatterySwitch()?.click(); });
    check(Boolean(lowBatterySlider()), "Turning peripheral low-battery alert back on restores the threshold slider");
    const layoutKeys = ["fuyu-custom-panels", "fuyu-collapsed-items"].map((key) => [key, localStorage.getItem(key)] as const);
    await act(async () => { for (const title of ["外设电量放到展开的面板", "外设电量显示在收起的岛上"]) settingRow(title)?.querySelector<HTMLInputElement>("input[type=checkbox]")?.click(); });
    check(/"widget":"peripheral-battery"/.test(localStorage.getItem("fuyu-custom-panels") ?? "") && /"id":"peripheral-battery","zone":"right"}/.test(localStorage.getItem("fuyu-collapsed-items") ?? ""), "The device battery switches on System alerts put the widget on the Fuyu panel and the item on the collapsed bar");
    for (const [key, value] of layoutKeys) if (value === null) localStorage.removeItem(key); else localStorage.setItem(key, value);
    await openPage("general"); check(texts(".settings-group__title") === "启动与语言|桌面上显示什么" && !texts(".settings-row__title").includes("最小化按钮"), "General opens on startup and language, then what shows on the desktop");
    await checkSystemPermissions(check, { openPage, settingRow, commands });
    await openPage("generalNetwork"); check(texts(".settings-group__title") === "网络代理|GitHub 加速", "Network is a tab of its own with the proxy and GitHub acceleration");
    const proxyModeRow = settingRow("代理模式");
    const proxyManualButton = [...(proxyModeRow?.querySelectorAll<HTMLButtonElement>("button") ?? [])].find((button) => button.textContent === "手动代理");
    check(Boolean(proxyModeRow?.textContent?.includes("http://127.0.0.1:7890")) && !settingRow("代理地址"), "Network proxy defaults to system mode, showing detected proxy without manual fields");
    await act(async () => { proxyManualButton?.click(); });
    check(Boolean(settingRow("代理地址")) && Boolean(document.querySelector(".settings-advanced")), "Switching network proxy to manual shows server address row and advanced auth/bypass drawer");
    const proxySystemButton = [...(proxyModeRow?.querySelectorAll<HTMLButtonElement>("button") ?? [])].find((button) => button.textContent === "跟随系统");
    await act(async () => { proxySystemButton?.click(); });
    await checkGithubMirrors(check, { settingRow, commands });
    await openPage("generalData"); check(texts(".settings-group__title") === "数据|升级前的备份" && texts(".settings-row__title").includes("0.3.9 → 0.4.0") && !document.querySelector(".settings-backup__status--error"), "Data and backup tab shows data folder, backup and pre-update backups");
    await openPage("generalApi");
    const localApi = [...document.querySelectorAll<HTMLElement>(".settings-group")].find((group) => group.querySelector(".settings-group__title")?.textContent === "连接与凭据"); await act(async () => { [...(localApi?.querySelectorAll<HTMLElement>(".settings-row") ?? [])].find((row) => row.textContent?.startsWith("访问令牌"))?.querySelector<HTMLButtonElement>(".settings-row__control button")?.click(); });
    check(Boolean(document.querySelector(".settings-status-card--ok")?.textContent?.includes("运行中")) && Boolean(localApi?.textContent?.includes("http://127.0.0.1:39271/v1")) && commands.includes("copy_local_api_token") && !/[0-9a-f]{64}/.test(localApi?.textContent ?? ""), "The local API page shows a running status card and connection group, copies the token through Rust and never shows it");
    check(!categories().includes("generalApi") && element(".settings-tabs__tab--active").dataset.tab === "generalApi",
      "The local API is the last tab of General");
    const capabilityTitles = texts(".settings-capability-card__title");
    await until(() => texts(".settings-group__title").includes("插件提供的工具"));
    check(texts(".settings-group__title") === "连接与凭据|权限|开放的能力|试一下|给 AI 工具用（MCP）|插件提供的工具" && ["待办和每日笔记", "AI Agent 状态灯", "弹消息", "剪贴板历史"].every((title) => capabilityTitles.includes(title)),
      "The page has connection, permissions, capability cards, an example to try, the MCP setup and the tools running plugins offer");
    await checkMcpSetup(check, commands);
    const example = element(".local-api-example__code").textContent ?? "";
    check(example.includes("local-api.json") && example.includes("http://127.0.0.1:39271/v1/health") && !/[0-9a-f]{64}/.test(element(".editor-panel").textContent ?? ""),
      "The example reads the token from the config file and calls the health route; the page never shows the token");
    await checkLocalApiNotify(check);

    const storedSettings = () => JSON.parse(localStorage.getItem("fuyu-settings") ?? "{}") as { opacity?: number; carryOverIncompleteTodos?: boolean; autoTuckHoldMusic?: boolean; autoTuckHoldMessages?: boolean; lyricsIslandCenter?: boolean; maximizedAutoTuck?: boolean };
    check(!document.querySelector(".appearance-reset"), "Reset appearance is not offered outside the theme page");
    await openPage("appearance"); check(document.querySelector(".position-diagram__screen--active .position-diagram__island") && !document.querySelector(".preset-name-input"), "Appearance > Position and size draws the screens and sizes; the look and the saved themes are in their own tabs");
    await checkTopBarPlacement(check, openPage);
    await checkDesktopWidgetsSettings(check, openPage);
    const layoutReset = () => [...document.querySelectorAll<HTMLButtonElement>(".appearance-reset")].find((button) => button.textContent === "恢复默认外观");
    const stored = () => JSON.parse(localStorage.getItem("fuyu-settings") ?? "{}") as { opacity?: number; showTitle?: boolean };
    const before = stored(); await act(async () => { layoutReset()!.click(); }); await click(".appearance-reset--danger");
    check(stored().opacity === before.opacity && stored().showTitle === DEFAULT_SETTINGS.showTitle, "Appearance has its own reset, for sizes and display only");
    await openPage("theme"); await click(".appearance-reset");
    check(storedSettings().opacity === 60, "The first reset click only asks for confirmation");
    await click(".appearance-reset__confirm .appearance-reset:not(.appearance-reset--danger)");
    check(storedSettings().opacity === 60 && document.querySelector(".appearance-reset"), "Cancelling keeps the appearance");
    await click(".appearance-reset"); await click(".appearance-reset--danger");
    check(storedSettings().opacity === DEFAULT_SETTINGS.opacity && storedSettings().carryOverIncompleteTodos === false, "Confirming resets the appearance and keeps todo settings");
    await openPage("themeStyle"); await checkPanelFadeSettings(check); await checkIdleDimSettings(check); await checkGlassLooks(check); await checkNotchPreview(check);
    await openPage("agentRings"); await checkClaudeGap(check, openPage); await checkUsageRingsRecovery(check); await checkCostBreakdown(check);
    await openPage("agentAlerts"); await checkAgentNoticeSettings(check);
    await openPage("islandLayout"); await checkIslandLayout(check); await checkIslandPages(check); await checkCustomPanels(check);
    await checkCollapsedLanes(check);
    await openPage("clipboardHistory"); await checkClipboardStorage(check);

    await openPage("theme");
    await checkThemeMarket(check, () => openPage("overview"));

    await openPage("music");
    const waveLink = () => settingRow("在收起的岛上显示音乐波形")?.querySelector<HTMLButtonElement>(".settings-link-button");
    check(waveLink()?.textContent === "右侧第 5 个 · 调整 ›" && !settingRow("在收起的岛上显示音乐波形")?.querySelector("input"), "The music page only links to where the wave sits on the island");
    await act(async () => { waveLink()!.click(); await new Promise((resolve) => setTimeout(resolve, 50)); });
    check(document.querySelector(".settings-sidebar__item[data-category='islandLayout']")?.getAttribute("aria-current") === "page"
      && document.querySelector(".lane-chip[data-item='music']")?.classList.contains("lane-chip--found"), "Its link opens the island layout and points at the music chip");

    await openPage("behaviorTuck");
    const holdRow = (title: string) => settingRow(title)?.querySelector<HTMLInputElement>("input");
    const holdChip = (label: string) => [...(settingRow("这些时候不收起")?.querySelectorAll<HTMLButtonElement>("button") ?? [])].find((button) => button.textContent === label);
    check(texts(".settings-group__title") === "隐藏后的样子|什么时候收起|露出" && texts(".tuck-settings__strip-row .settings-thumbs__label") === "标准露边|极简细线|贴边隐身" && Boolean(document.querySelector(".tuck-preview .tuck-mock__island")),
      "Tuck opens on a live preview and picks the tucked edge from three thumbnails");
    check(!settingRow("这些时候不收起"), "Idle tuck holds are hidden while idle tuck is off");
    await act(async () => { holdRow("闲置时贴边隐藏")!.click(); });
    check(["待办", "Agent", "消息"].every((label) => holdChip(label)?.getAttribute("aria-pressed") === "true") && holdChip("音乐")?.getAttribute("aria-pressed") === "false",
      "Idle tuck holds are one row of chips: todo, agent and unread messages on, music off by default");
    check(!settingRow("这些时候不收起")?.closest("details") && [...document.querySelectorAll<HTMLElement>(".settings-group")].find((group) => group.querySelector(".settings-group__title")?.textContent === "露出")?.querySelector(".settings-row:last-child .settings-row__title")?.textContent === "最小化按钮" && settingRow("鼠标移到隐藏的岛上")?.checkVisibility(),
      "The holds stay in view and the minimize button closes the Sliding out group");
    const tuckedHover = settingRow("鼠标移到隐藏的岛上");
    const tuckedHoverButton = (label: string) => [...(tuckedHover?.querySelectorAll<HTMLButtonElement>("button") ?? [])].find((button) => button.textContent === label);
    check(tuckedHoverButton("只露出岛")?.getAttribute("aria-pressed") === "true", "Hovering a tucked island only slides it out by default");
    await act(async () => { tuckedHoverButton("展开面板")?.click(); });
    check((JSON.parse(localStorage.getItem("fuyu-settings") ?? "{}") as { tuckedHoverAction?: string }).tuckedHoverAction === "expand"
      && tuckedHoverButton("展开面板")?.getAttribute("aria-pressed") === "true",
      "Choosing to open the panel from a tucked island is saved");
    check(tuckedHover && tuckedHover.scrollWidth <= tuckedHover.clientWidth, "The tucked-hover choice fits its row");
    const autoTuckTitles = ["游戏时贴边隐藏", "前台窗口最大化时自动贴边", "浏览器在前台时自动贴边"];
    check(holdRow("游戏时贴边隐藏")?.checked === true && holdRow("前台窗口最大化时自动贴边")?.checked === false && holdRow("浏览器在前台时自动贴边")?.checked === false && autoTuckTitles.every((title) => { const row = settingRow(title); return Boolean(row && row.closest(".settings-group")?.querySelector(".settings-group__title")?.textContent === "什么时候收起" && row.scrollWidth <= row.clientWidth); }), "When-to-tuck lists game, maximized and browser auto-tuck switches without overflowing");
    await act(async () => { holdRow("前台窗口最大化时自动贴边")!.click(); }); await openPage("behaviorPower");
    check(holdRow("前台窗口最大化时自动贴边")?.checked === true && storedSettings().maximizedAutoTuck === true, "Tuck and Full-screen pages share the same maximizedAutoTuck switch");
    await act(async () => { holdRow("前台窗口最大化时自动贴边")!.click(); }); await openPage("behaviorTuck");
    await act(async () => { holdChip("消息")!.click(); }); await act(async () => { holdChip("音乐")!.click(); }); await openPage("music");
    check(holdRow("音乐播放中不收起")?.checked === true && storedSettings().autoTuckHoldMusic === true && storedSettings().autoTuckHoldMessages === false, "The music page shows the same stay-out-while-playing switch as Behavior");
    const prevLyricsOn = Boolean(holdRow("在收起的岛上显示当前歌词")?.checked), prevCenter = Boolean(storedSettings().lyricsIslandCenter);
    if (!prevLyricsOn) await act(async () => { holdRow("在收起的岛上显示当前歌词")!.click(); }); check(holdRow("音乐信息居中")?.checked === false, "Center music info starts off under the island lyrics switch"); await act(async () => { holdRow("音乐信息居中")!.click(); }); check(storedSettings().lyricsIslandCenter === true, "Toggling Center music info persists lyricsIslandCenter"); if (holdRow("音乐信息居中")?.checked !== prevCenter) await act(async () => { holdRow("音乐信息居中")!.click(); }); if (holdRow("在收起的岛上显示当前歌词")?.checked !== prevLyricsOn) await act(async () => { holdRow("在收起的岛上显示当前歌词")!.click(); });

    const agentPolls = () => commands.filter(command => command === "get_agent_status").length;
    const pollsAway = agentPolls();
    await act(async () => { await new Promise(resolve => setTimeout(resolve, 1_200)); });
    check(agentPolls() === pollsAway, "Agent status is not polled while its page is closed");

    await act(async () => {
      localStorage.setItem("fuyu-settings-focus", JSON.stringify({ section: "savePath", requestedAt: Date.now() }));
      window.dispatchEvent(new StorageEvent("storage", { key: "fuyu-settings-focus", newValue: "x", storageArea: localStorage }));
    });
    check(element(".settings-sidebar__item[data-category='todos']").getAttribute("aria-current") === "page", "A save path request from the island opens the todos page");
    check(document.querySelector(".editor-panel .save-path-panel--attention"), "A save path request from the island highlights the save path");
    await click(".save-path-panel .settings-link-button");
    await act(async () => { await new Promise(resolve => setTimeout(resolve, 1_500)); });
    check(document.querySelector(".save-path-panel .save-path-saved"), "The saved confirmation stays long enough to notice");

    await checkMessageSources(check, openPage);
    const rows = () => [...document.querySelectorAll<HTMLElement>(".mail-settings__account")];
    check(rows().length === 2 && rows()[0].textContent?.includes("demo@qq.com"), "The mail page lists every mailbox");
    const rowButton = (row: number, text: string) => [...rows()[row].querySelectorAll<HTMLButtonElement>("button")].find((button) => button.textContent?.includes(text));
    await act(async () => { rowButton(1, "重新授权")!.click(); });
    const formEmail = () => element<HTMLInputElement>(".mail-settings__form input[type='email']");
    check(formEmail().value === "louis@163.com" && formEmail().disabled && !document.querySelector(".mail-settings__form input[type='text']"),
      "Re-authorizing fixes the address and hides the server field");
    await act(async () => { [...document.querySelectorAll<HTMLButtonElement>(".mail-settings__form button")].find((button) => button.textContent === "取消")!.click(); });
    await act(async () => { rowButton(0, "断开")!.click(); });
    check(!mailCalls.some((call) => call.command === "disconnect_qq_mail") && document.querySelector(".mail-settings__confirm"), "The first disconnect click only asks for confirmation");
    await act(async () => { rowButton(0, "确认断开")!.click(); });
    check(mailCalls.some((call) => call.command === "disconnect_qq_mail" && call.args.email === "demo@qq.com") && rows().length === 1,
      "Confirming disconnects and removes the mailbox");
    await act(async () => { [...document.querySelectorAll<HTMLButtonElement>(".settings-link-button")].find((link) => link.textContent === "添加邮箱")!.click(); }); await type(formEmail(), "new@example.edu.cn");
    await type(element<HTMLInputElement>(".mail-settings__form input[type='password']"), "code");
    check(!document.querySelector(".mail-settings__form input[type='text']"), "The server field stays out of the way until it is asked for");
    await act(async () => { [...document.querySelectorAll<HTMLButtonElement>(".mail-settings__form button")].find((button) => button.textContent === "自己填服务器")!.click(); });
    await type(element<HTMLInputElement>(".mail-settings__form input[type='text']"), "imap.example.edu.cn");
    await act(async () => { element<HTMLButtonElement>(".mail-settings__form button[type='submit']").click(); });
    check(mailCalls.some((call) => call.command === "connect_qq_mail" && call.args.host === "imap.example.edu.cn") && rows().length === 2,
      "Adding a mailbox sends the typed server and lists it");
    const saved = JSON.parse(localStorage.getItem("fuyu-qq-mail-settings") ?? "{}") as { accounts?: { email: string; host: string }[] };
    check(saved.accounts?.some((account) => account.email === "new@example.edu.cn" && account.host === "imap.example.edu.cn"),
      "The typed server is saved with the mailbox");
    await checkMessageNotice(check, openPage);

    await openPage("agentConnect");
    check(texts(".settings-subtabs__tab") === "连接状态|编辑器与标记|审批" && texts(".settings-page__title") === "AI Agent"
      && element(".settings-sidebar__item--active").dataset.category === "agents",
      "AI Agent's connection tab holds three pages: connection state, editors and marker, and approvals");
    await act(async () => { await new Promise(resolve => setTimeout(resolve, 50)); });
    const connectGroups = [...document.querySelectorAll<HTMLElement>(".settings-group")];
    const markerGroup = connectGroups.find((group) => group.textContent?.includes("回复状态标记"));
    check(markerGroup && connectGroups.indexOf(markerGroup) === 0 && markerGroup.textContent!.includes("推荐打开") && !connectGroups.some((group) => group.textContent?.includes("安装/修复")), "The connection page opens with the reply status marker, marked as recommended, and no longer has the hooks card");
    const markerSwitch = markerGroup?.querySelector<HTMLInputElement>("[role='switch']");
    check(markerSwitch && !markerSwitch.checked && markerGroup!.textContent!.includes(REPLY_MARKER.path) && markerGroup!.querySelector("pre")?.textContent === REPLY_MARKER.content && markerGroup!.textContent!.includes(`实际写在 ${REPLY_MARKER.target}`) && markerGroup!.querySelector(".agent-reply-marker__file--error")?.textContent?.includes("这个文件指向的位置已经不在了"),
      "The reply status marker is off by default and shows each agent's prompt file (a link names its target, a dangling one says the place is gone) and the text it would write");
    await act(async () => { markerSwitch!.click(); });
    await act(async () => { await new Promise(resolve => setTimeout(resolve, 20)); });
    check(replyMarkerCalls.join() === "true" && markerSwitch!.checked, "Switching the reply status marker on writes it");
    await checkAgentConfigDirs(check);

    await openPage("agentRemote"); await act(async () => { await new Promise(resolve => setTimeout(resolve, 50)); });
    check(/devbox.*nas/s.test(element(".editor-panel").textContent ?? "") && texts(".settings-group__title").includes("SSH 代理隧道"), "The SSH remote page lists both the remote hosts and the SSH proxy tunnel section");
    await openPage("agents"); await act(async () => { await new Promise(resolve => setTimeout(resolve, 50)); });
    check(agentPolls() > pollsAway, "The on-the-island page reads the agents' state");
    const summary = element(".agent-hooks-summary"), installAll = summary.querySelector<HTMLButtonElement>(".agent-hook-action--fix");
    check(summary.textContent?.includes("还没有连接任何 Agent") && installAll?.textContent === "全部连接", "With no hooks anywhere the agents page opens with a summary that offers Install all");
    await act(async () => { installAll!.click(); await new Promise(resolve => setTimeout(resolve, 20)); });
    check(commands.includes("install_agent_status_hooks") && element(".settings-tabs__tab--active").dataset.tab === "agents", "Install all on the agents page installs every hook, remote hosts included");
    const codexInstall = element('.agent-provider-card[data-provider="codex"]').querySelector<HTMLButtonElement>(".agent-hook-action--install");
    check(codexInstall?.textContent === "连接", "A card whose agent has no hooks yet offers its own Install");
    await act(async () => { codexInstall!.click(); await new Promise(resolve => setTimeout(resolve, 20)); });
    check(commands.includes("install_agent_hooks") && !commands.includes("uninstall_agent_status_hooks"), "Install on a card sets up that agent alone");
    check(texts(".settings-group__title").includes("连接设置") && document.body.textContent?.includes("自动连接新 Agent") && document.body.textContent?.includes("全部重新连接"), "The hook settings group has the auto setup switches and Reinstall all");
    const primaryCards = [...document.querySelectorAll<HTMLElement>(".agent-provider-grid:not(.agent-provider-grid--more) .agent-provider-card")], moreToggle = element<HTMLButtonElement>(".agent-providers__more-toggle");
    check(primaryCards.map((card) => card.dataset.provider).join("|") === "codex|claudeCode" && moreToggle.getAttribute("aria-expanded") === "false", "Detected agents are shown in the primary grid while undetected ones start folded");
    await act(async () => { moreToggle.click(); }); check(moreToggle.getAttribute("aria-expanded") === "true" && document.querySelectorAll(".agent-provider-grid--more .agent-provider-card").length > 0, "Expanding more agents reveals the rest of the supported agents");
    localStorage.removeItem("fuyu-agent-session-filters");
    await openPage("agentSessions");
    const filterGroup = () => [...document.querySelectorAll<HTMLElement>(".settings-group")].find((group) => group.textContent?.includes("隐藏会话"))!;
    const filterInput = filterGroup().querySelector<HTMLInputElement>(".session-filter__form input")!;
    await type(filterInput, "E:\\Projects\\scratch");
    await act(async () => { filterGroup().querySelector<HTMLFormElement>(".session-filter__form")!.requestSubmit(); });
    const savedFilters = JSON.parse(localStorage.getItem("fuyu-agent-session-filters") ?? "[]") as { kind: string; value: string }[];
    check(savedFilters.length === 1 && savedFilters[0].kind === "folder" && savedFilters[0].value === "E:\\Projects\\scratch" && filterInput.value === "" && filterGroup().querySelector(".session-filter__value")?.textContent === "E:\\Projects\\scratch", "Adding a hide-sessions rule saves and lists it");
    await act(async () => { filterGroup().querySelector<HTMLButtonElement>(".session-filter__remove")!.click(); });
    check(localStorage.getItem("fuyu-agent-session-filters") === "[]" && !filterGroup().querySelector(".session-filter__value"), "Removing the rule clears it");

    localStorage.removeItem("fuyu-about-tab");
    await click(".settings-sidebar__item[data-category='about']");
    const aboutTab = () => document.querySelector(".settings-tabs__tab--active")?.getAttribute("data-tab");
    check(texts(".settings-tabs__tab") === "概览|更新日志|插件系统|帮助和交流群|贡献者" && aboutTab() === "about", "About starts on the overview, with the changelog, the plugin system, help and contributors as tabs beside it");
    const hero = element(".about-hero");
    check(hero.querySelector(".about-hero__name")?.textContent === "浮屿" && hero.getBoundingClientRect().height >= hero.scrollHeight - 1, "The overview shows the app's card, not clipped");
    check(document.querySelectorAll(".about-hero__links .about-hero__link").length === 4 && !document.querySelector(".about-logo-pill") && texts(".settings-group__title").includes("重置与退出") && !document.querySelector(".version-history__row"), "The overview card holds the four links, the title has no logo pill, reset and quit stay on the overview, and the changelog has its own tab");
    await click(".settings-tabs__tab[data-tab='aboutChangelog']");
    check(document.querySelector(".version-history__row") && document.querySelectorAll(".version-history__item--open").length === 1 && localStorage.getItem("fuyu-about-tab") === "changelog", "The changelog tab lists the releases with one open, and is remembered");
    await openPage("general");
    await click(".settings-sidebar__item[data-category='about']");
    check(aboutTab() === "aboutChangelog", "Coming back to About from the sidebar reopens the last tab");
    await checkAboutPlugins(check);
    await checkAiPurposeOverrides(check, () => openPage("aiServices"));
    await click(".settings-sidebar__item[data-category='about']");
    localStorage.setItem("fuyu-settings-focus", JSON.stringify({ section: "updates", requestedAt: Date.now(), tab: "help" }));
    await act(async () => { window.dispatchEvent(new StorageEvent("storage", { key: "fuyu-settings-focus", newValue: "{}" })); });
    check(aboutTab() === "aboutHelp" && texts(".settings-group__title").includes("帮助") && localStorage.getItem("fuyu-about-tab") === "help", "A jump to updates with a tab opens that tab and remembers it");
    await checkAboutHelp(check);
    localStorage.setItem("fuyu-settings-focus", JSON.stringify({ section: "updates", requestedAt: Date.now() }));
    await act(async () => { window.dispatchEvent(new StorageEvent("storage", { key: "fuyu-settings-focus", newValue: "{}" })); });
    check(aboutTab() === "about", "A jump to updates without a tab lands on the overview");
    const aboutLink = (label: string) => [...document.querySelectorAll<HTMLButtonElement>(".settings-link-button")].find((button) => button.textContent === label);
    await act(async () => { aboutLink("重置")!.click(); });
    check(aboutLink("确认重置") && aboutLink("取消"), "Reset all settings asks first");
    check(storedSettings().carryOverIncompleteTodos === false, "Asking changes nothing yet");
    await act(async () => { aboutLink("确认重置")!.click(); await new Promise(resolve => setTimeout(resolve, 20)); });
    check(storedSettings().carryOverIncompleteTodos === DEFAULT_SETTINGS.carryOverIncompleteTodos && !aboutLink("确认重置"), "Confirming resets every setting, not just the appearance");
    await act(async () => { aboutLink("退出")!.click(); }); check(commands.includes("quit_island"), "Quit asks the island to exit");

    const closeCount = () => commands.filter((command) => command === "plugin:window|close").length;
    const beforeClose = closeCount();
    const sidebarSearch = element<HTMLInputElement>(".settings-sidebar__search input");
    await type(sidebarSearch, "主题");
    await act(async () => { sidebarSearch.dispatchEvent(new KeyboardEvent("keydown", { key: "Escape", bubbles: true, cancelable: true })); });
    check(sidebarSearch.value === "" && closeCount() === beforeClose, "Escape clears a non-empty sidebar search without closing the settings window");
    await act(async () => { window.dispatchEvent(new KeyboardEvent("keydown", { key: "Escape", bubbles: true, cancelable: true })); });
    check(closeCount() === beforeClose + 1, "Pressing Escape closes the settings window");

    await act(async () => { root.unmount(); });
    document.documentElement.dataset.testResult = "passed";
  } catch (error) {
    document.documentElement.dataset.testResult = "failed"; messages.push(`FAIL ${String(error)}`); console.error(error);
  } finally {
    restore(); document.getElementById("results")!.textContent = messages.join("\n");
  }
}
