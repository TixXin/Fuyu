import { act, StrictMode } from "react";
import { createRoot } from "react-dom/client";
import { emit } from "@tauri-apps/api/event";
import { mockIPC } from "@tauri-apps/api/mocks";
import "../../../src/desktop/ui/styles/tokens.css";
import "../../../src/desktop/ui/styles/fonts.css";
import { I18nProvider, LOCALE_STORAGE_KEY } from "../../../src/desktop/ui/i18n";
import { TrayMenuCard } from "../../../src/desktop/ui/windows/tray-menu/TrayMenuCard";
import { TrayMenuWindow } from "../../../src/desktop/ui/windows/tray-menu/TrayMenuWindow";
import { TRAY_MENU_LAYOUTS, TRAY_MENU_LAYOUT_KEY, TRAY_PLUGIN_CARDS_KEY } from "../../../src/desktop/ui/windows/tray-menu/storage";
import type { TrayMenuState } from "../../../src/desktop/ui/windows/tray-menu/api";
import type { TrayCardData, TrayCardHandlers } from "../../../src/desktop/ui/windows/tray-menu/types";
import { STORAGE_KEY, loadSettings, saveSettings } from "../../../src/desktop/ui/lib/settings/storage";
import { trayCardFixtures } from "./trayMenuFixtures";

const params = new URLSearchParams(location.search);
const automated = params.has("test");
const english = document.documentElement.dataset.lang === "en";
Object.assign(globalThis, { isTauri: true, IS_REACT_ACT_ENVIRONMENT: automated });
const storedBefore = Object.entries(localStorage);
function restoreStorage() {
  localStorage.clear();
  for (const [name, value] of storedBefore) localStorage.setItem(name, value);
}
window.addEventListener("pagehide", restoreStorage);
localStorage.clear();
localStorage.setItem(LOCALE_STORAGE_KEY, english ? "en" : "zh-CN");
const realMatchMedia = window.matchMedia.bind(window);
let systemDarkMatches = true;
const darkListeners = new Set<() => void>();
window.matchMedia = (query: string) => {
  if (!query.includes("prefers-color-scheme: dark")) return realMatchMedia(query);
  const base = realMatchMedia(query);
  return {
    media: base.media,
    onchange: null,
    get matches() { return systemDarkMatches; },
    addListener: () => {},
    removeListener: () => {},
    addEventListener: (_type: string, listener: EventListenerOrEventListenerObject) => {
      if (typeof listener === "function") darkListeners.add(() => listener(new MediaQueryListEvent("change", { matches: systemDarkMatches })));
    },
    removeEventListener: () => {},
    dispatchEvent: () => true,
  } as MediaQueryList;
};

const fx = trayCardFixtures();
Date.now = () => fx.now;
let windowState: TrayMenuState = fx.state;
let islandNotch: { width: number; height: number; simulated: boolean } | null = null;
const calls: string[] = [];
mockIPC((command, args) => {
  calls.push(`${command}:${JSON.stringify(args ?? {})}`);
  switch (command) {
    case "tray_menu_state": return windowState;
    case "get_island_notch": return islandNotch;
    case "get_launch_at_startup": return true;
    case "get_clipboard_history": return { settings: { shortcut: "Ctrl+Shift+W", shortcutEnabled: true }, items: [] };
    case "get_media_state": return fx.mediaState;
    case "media_play_pause": return { ...fx.mediaState, playbackStatus: "paused" };
    case "get_calendar_events": return { events: fx.events, problems: [], fetchedAt: fx.now, fromMs: 0, toMs: 0, sourceCount: 1 };
    case "list_agent_sessions": return fx.sessions;
    case "get_builtin_plugins": return builtinList(new Set());
    default: return null;
  }
}, { shouldMockEvents: true });

function builtinList(off: ReadonlySet<string>) {
  return ["todos", "calendar", "music", "clipboard", "screenshot", "file-shelf", "translation", "agents"].map((id) => ({ id, kind: "builtin", enabled: !off.has(id), background: [], config: {} }));
}

const noop: TrayCardHandlers = { onAction: () => {}, onDnd: () => {}, onAutostart: () => {}, onPlayPause: () => {}, onNext: () => {}, onJoin: () => {}, onOpenPluginSettings: () => {} };
const galleryData: TrayCardData = { state: fx.state, shortcuts: fx.shortcuts, off: new Set(), cards: [], dnd: false, autostart: true, media: fx.media, meeting: fx.meeting, agents: fx.agents, now: fx.now };

function Gallery() {
  return (
    <>
      {(["dark", "light"] as const).map((tone) =>
        TRAY_MENU_LAYOUTS.map((layout) => (
          <div key={`${tone}-${layout}`} className={tone === "light" ? "cell light island-light" : "cell"} data-cell={`${layout}-${tone}`}>
            <h3>{`${layout} · ${tone}`}</h3>
            <TrayMenuCard layout={layout} light={tone === "light"} data={galleryData} handlers={noop} />
          </div>
        )),
      )}
    </>
  );
}

const gallery = createRoot(document.getElementById("gallery")!);
const win = createRoot(document.getElementById("window")!);
const render = () => {
  gallery.render(<StrictMode><I18nProvider><Gallery /></I18nProvider></StrictMode>);
  win.render(<StrictMode><I18nProvider><TrayMenuWindow /></I18nProvider></StrictMode>);
};
if (automated) await act(async () => render());
else render();

const messages: string[] = [];
function check(condition: unknown, label: string) {
  if (!condition) throw new Error(label);
  messages.push(`PASS ${label}`);
}
const $ = <T extends HTMLElement = HTMLElement>(selector: string, root: ParentNode = document) => root.querySelector<T>(selector);
const $$ = <T extends HTMLElement = HTMLElement>(selector: string, root: ParentNode = document) => [...root.querySelectorAll<T>(selector)];
const settle = () => act(async () => {
  await new Promise((resolve) => setTimeout(resolve, 30));
  await new Promise((resolve) => requestAnimationFrame(() => requestAnimationFrame(resolve)));
});
const card = () => $("#window .tray-card")!;
const key = (target: Element, name: string) => act(async () => {
  target.dispatchEvent(new KeyboardEvent("keydown", { key: name, bubbles: true, cancelable: true }));
});
const setLayout = (layout: string) => act(async () => {
  localStorage.setItem(TRAY_MENU_LAYOUT_KEY, layout);
  window.dispatchEvent(new StorageEvent("storage", { key: TRAY_MENU_LAYOUT_KEY }));
});
const setSystemDark = (dark: boolean) => act(async () => {
  systemDarkMatches = dark;
  darkListeners.forEach((listener) => listener());
});
const updateIslandSettings = (patch: Partial<ReturnType<typeof loadSettings>>) => act(async () => {
  saveSettings({ ...loadSettings(), ...patch });
  window.dispatchEvent(new StorageEvent("storage", { key: STORAGE_KEY }));
});
const openCard = () => act(async () => { await emit("tray-menu-open"); });
const actions = () => calls.filter((call) => call.startsWith("tray_menu_action"));

function overflowing(root: HTMLElement) {
  const edge = root.getBoundingClientRect().right + 0.5;
  return $$("button, .tray-card__label, .tray-card__switch-label", root).filter((el) => el.getBoundingClientRect().right > edge || (el.matches(".tray-card__tile .tray-card__label") && el.scrollWidth > el.clientWidth + 1));
}

async function runChecks() {
  try {
    await settle();
    for (const cell of $$("[data-cell]")) {
      const c = $(".tray-card", cell)!;
      check(overflowing(c).length === 0, `${cell.dataset.cell}：${english ? "英文" : "中文"}没有溢出卡片的按钮和文字`);
    }
    check($$(".tray-card--light").length === 3 && $$("[data-cell$='-dark'] .tray-card--light").length === 0, "三版各有深色和浅色");

    await openCard();
    await settle();
    check(card()?.dataset.layout === "entry", "没设过时默认 A 入口型");
    const resize = calls.filter((call) => call.startsWith("tray_menu_resize")).slice(-1)[0];
    check(resize && /"width":3\d\d/.test(resize) && /"height":[1-9]\d\d/.test(resize), "量出卡片大小后调 tray_menu_resize");
    check(document.activeElement === $$("button", card())[0], "打开时焦点在第一个按钮");
    check(!$("[data-plugin-command]", card()) && !$(`[role=group][aria-label="${english ? "Plugin commands" : "插件命令"}"]`, card()), "没有插件命令时卡片里不多出一组");

    const first = $$("button", card())[0];
    await key(first, "ArrowRight");
    check(document.activeElement === $$("button", card())[1], "→ 移到下一个按钮");
    await key(document.activeElement!, "ArrowDown");
    check(card().contains(document.activeElement) && document.activeElement !== $$("button", card())[1], "↓ 移到下一行");

    const switches = $$("[role=switch]", card());
    check(switches.length === 3 && switches.every((sw) => sw.hasAttribute("aria-checked")), "A 的三个开关是 role=switch，带 aria-checked");
    const dndBefore = loadSettings().gameDoNotDisturb;
    check(switches[0].getAttribute("aria-checked") === String(dndBefore), "游戏勿扰开关读岛的设置");
    await act(async () => switches[0].click());
    check(loadSettings().gameDoNotDisturb === !dndBefore && switches[0].getAttribute("aria-checked") === String(!dndBefore), "游戏勿扰开关写进岛的设置");
    window.dispatchEvent(new StorageEvent("storage", { key: STORAGE_KEY }));

    const before = actions().length;
    await act(async () => switches[1].click());
    check(actions().slice(before).join() === 'tray_menu_action:{"action":"toggle_clipboard_pause","arg":null}', "暂停剪贴板记录走 tray_menu_action，不额外发 close");

    const translate = $$("button", card()).find((button) => button.getAttribute("aria-label")?.startsWith(english ? "Translate" : "翻译"))!;
    check(translate.getAttribute("aria-disabled") === "true", "翻译关掉时格子标成不可用");
    await act(async () => translate.click());
    check(actions().slice(-1)[0]?.includes("open_settings"), "点关掉的功能去设置里开");

    const agentPage = $$("button", card()).find((button) => button.getAttribute("aria-label")?.includes(english ? "Agents" : "AI 代理"))!;
    await act(async () => agentPage.click());
    check(actions().slice(-1)[0] === 'tray_menu_action:{"action":"open_page","arg":"agent"}', "打开 Agent 页带上页面参数");

    localStorage.removeItem("fuyu-settings-focus");
    await act(async () => $("[data-action='plugin-settings']", card())!.click());
    check(actions().slice(-1)[0] === 'tray_menu_action:{"action":"open_settings","arg":"pluginSettings"}' && localStorage.getItem("fuyu-settings-focus") === null, "页头的插件设置按钮打开设置并跳到插件设置页");

    await key($$("button", card())[0], "Escape");
    check(actions().slice(-1)[0]?.includes('"close"'), "Esc 调 tray_menu_action(\"close\")");

    await setLayout("status");
    await openCard();
    await settle();
    check(card().dataset.layout === "status", "改了样式后再打开换成 B 状态型（监听 storage）");
    check($(".tray-card__cover img", card()) && $(".tray-card__mini", card()) && $(".tray-card__dot--waiting", card()), "B 版显示正在放的歌、可加入的会议和等你的 Agent");
    await act(async () => $<HTMLButtonElement>(`[aria-label="${english ? "Pause" : "暂停"}"]`, card())!.click());
    check(calls.some((call) => call.startsWith("media_play_pause")) && $(`[aria-label="${english ? "Play" : "播放"}"]`, card()), "播放 / 暂停用媒体的命令，按钮跟着变");

    await setLayout("compact");
    windowState = { ...fx.state, platform: "macos", updateAvailable: null };
    await openCard();
    await settle();
    check(card().dataset.layout === "compact" && $$("[role=switch]", card()).length === 1, "C 精简型只有一个开关");
    check(!$(".tray-card__badge", card()), "没有新版本时不显示「可更新」");

    await setLayout("nonsense");
    await settle();
    check(card().dataset.layout === "entry", "不认识的值按 A 入口型");
    check($$("kbd", card()).some((kbd) => kbd.textContent?.includes("⌘") || kbd.textContent?.includes("⌃")), "Mac 上快捷键写成符号");

    windowState = fx.state;
    await setLayout("entry");
    await openCard();
    await settle();

    const tiles = () => $$(".tray-card__entry-main > button", card()).length;
    const strip = () => $$(".tray-card__strip .tray-card__icon-button", card()).length;
    check(tiles() === 4 && strip() === 5 && $$("[role=switch]", card()).length === 3 && $$(".tray-card__knob", card()).every((knob) => getComputedStyle(knob).transitionProperty === "transform"), "功能都开着时入口齐全");
    await act(async () => { await emit("builtin-plugins-changed", builtinList(new Set(["file-shelf", "translation", "clipboard", "music"]))); });
    await settle();
    check(tiles() === 2 && strip() === 4 && $$("[role=switch]", card()).length === 2, "关掉一个功能后入口消失：A 版藏掉文件中转、翻译、剪贴板和暂停记录");
    await setLayout("status");
    await settle();
    check($$(".tray-card__pills > button", card()).length === 2 && !$(".tray-card__cover", card()), "关掉一个功能后入口消失：B 版藏掉翻译和音乐");
    await setLayout("compact");
    await settle();
    check($$(".tray-card__compact-row > button", card()).length === 2 && $$("[role=switch]", card()).length === 0, "关掉一个功能后入口消失：C 版藏掉翻译、剪贴板和暂停记录");
    await act(async () => { await emit("builtin-plugins-changed", builtinList(new Set())); });
    await setLayout("entry");
    await settle();
    check(tiles() === 4 && strip() === 5, "重新打开功能后入口回来");

    windowState = { ...fx.state, islandBehind: true };
    await openCard();
    await settle();
    const islandButton = () => $<HTMLButtonElement>(".tray-card__primary", card())!;
    check(islandButton().getAttribute("aria-pressed") === "false" && islandButton().textContent?.includes(english ? "Behind windows" : "在窗口下面"), "岛退到窗口下面时，岛按钮写明在窗口下面");
    await act(async () => islandButton().click());
    check(actions().slice(-1)[0] === 'tray_menu_action:{"action":"raise_island","arg":null}' && islandButton().getAttribute("aria-pressed") === "true", "这时点岛按钮是叫回最前，不是隐藏");
    windowState = fx.state;

    const savedSettingsBeforeIslandMenu = localStorage.getItem(STORAGE_KEY);
    const islandRows = [
      { id: "mail", name: english ? "New mail notifications from every account" : "新邮件提醒", shown: true },
      { id: "music", name: english ? "Music" : "音乐", shown: false },
      { id: "@ann/weather\nrefresh", name: english ? "Refresh the weather for every saved city now" : "现在刷新天气", shown: false, command: true },
    ];
    await setSystemDark(false);
    await updateIslandSettings({ themeMode: "dark", collapsedDark: false, islandForm: "top" });
    await act(async () => { await emit("tray-menu-open", null); });
    await settle();
    check(card().classList.contains("tray-card--light"), "浅色系统下托盘卡片跟随系统用浅色");
    await act(async () => { await emit("tray-menu-open", islandRows); });
    await settle();
    const islandCard = () => $("#window .tray-card--island");
    const rowSwitches = () => $$("[role=switch]", islandCard()!);
    check(islandCard() && rowSwitches().map((sw) => sw.getAttribute("aria-checked")).join() === "true,false", "带行打开时显示岛屿菜单，开关对上每项显不显示");
    check(!islandCard()!.classList.contains("tray-card--light") && !document.documentElement.classList.contains("island-light"), "浅色系统 + 默认深色岛下，岛屿右键菜单保持深色");
    check(document.activeElement === rowSwitches()[0] && document.documentElement.dataset.inputModality === "pointer" && getComputedStyle(rowSwitches()[0]).outlineStyle === "none", "鼠标打开岛屿菜单时不显示首项焦点框");
    await key(rowSwitches()[0], "ArrowDown");
    check(document.activeElement === rowSwitches()[1] && document.documentElement.dataset.inputModality === "keyboard" && (!rowSwitches()[1].matches(":focus") || getComputedStyle(rowSwitches()[1]).outlineStyle === "solid"), "按方向键导航时切换到键盘焦点模式");
    await act(async () => {
      islandCard()!.dispatchEvent(new PointerEvent("pointerdown", { bubbles: true }));
    });
    check(document.documentElement.dataset.inputModality === "pointer" && getComputedStyle(rowSwitches()[1]).outlineStyle === "none", "再用鼠标按下时隐藏焦点框");
    await key(rowSwitches()[1], "Tab");
    check(document.documentElement.dataset.inputModality === "keyboard", "按 Tab 导航时恢复键盘焦点框");
    await updateIslandSettings({ themeMode: "light", collapsedDark: false });
    await settle();
    check(islandCard()!.classList.contains("tray-card--light") && document.documentElement.classList.contains("island-light"), "浅色岛屿模式下岛屿右键菜单切换为浅色");
    const trackBox = $(".tray-card__track", islandCard()!)!.getBoundingClientRect();
    const channel = (value: number) => {
      const normalized = value / 255;
      return normalized <= 0.03928 ? normalized / 12.92 : ((normalized + 0.055) / 1.055) ** 2.4;
    };
    const parseRgba = (css: string) => {
      const [r = 0, g = 0, b = 0, a = 1] = (css.match(/[\d.]+/g) ?? []).map(Number);
      return { r, g, b, a };
    };
    const cardBg = parseRgba(getComputedStyle(islandCard()!).backgroundColor);
    const labelFg = parseRgba(getComputedStyle($(".tray-card__switch-label", rowSwitches()[1])!).color);
    const blended = {
      r: labelFg.r * labelFg.a + cardBg.r * (1 - labelFg.a),
      g: labelFg.g * labelFg.a + cardBg.g * (1 - labelFg.a),
      b: labelFg.b * labelFg.a + cardBg.b * (1 - labelFg.a),
    };
    const luminance = (rgb: { r: number; g: number; b: number }) => 0.2126 * channel(rgb.r) + 0.7152 * channel(rgb.g) + 0.0722 * channel(rgb.b);
    const [bright, dim] = [luminance(cardBg), luminance(blended)].sort((a, b) => b - a);
    check(trackBox.width < 30 && (bright + 0.05) / (dim + 0.05) >= 4.5, "岛屿右键菜单采用紧凑小号开关，浅色模式下文字对比度达标");
    await updateIslandSettings({ collapsedDark: true });
    await settle();
    check(!islandCard()!.classList.contains("tray-card--light"), "开启收起小岛保持深色后，岛屿右键菜单回到深色");
    islandNotch = { width: 200, height: 32, simulated: false };
    await updateIslandSettings({ collapsedDark: false, islandForm: "auto" });
    await act(async () => { await emit("tray-menu-open", islandRows); });
    await settle();
    check(!islandCard()!.classList.contains("tray-card--light"), "刘海形态恒深，岛屿右键菜单保持深色");
    islandNotch = null;
    await setSystemDark(true);
    await updateIslandSettings({ themeMode: "dark", collapsedDark: false });
    check(overflowing(islandCard()!).length === 0, `岛屿菜单：${english ? "英文" : "中文"}长名字不溢出卡片`);
    await act(async () => rowSwitches()[1].click());
    check(rowSwitches()[1].getAttribute("aria-checked") === "true" && calls.slice(-1)[0] === 'island_menu_action:{"action":"toggle","id":"music"}', "点一行就切换并发 island_menu_action toggle，不关菜单");
    const commandRow = () => $<HTMLButtonElement>("[data-plugin-command]", islandCard()!);
    check(commandRow()?.textContent?.includes(english ? "Refresh the weather" : "现在刷新天气") && rowSwitches().length === 2, "插件声明在岛菜单里的命令是一行按钮，不是开关");
    await act(async () => commandRow()!.click());
    check(calls.slice(-1)[0] === 'island_menu_action:{"action":"command","id":"@ann/weather\\nrefresh"}', "点插件命令发 island_menu_action command，带插件和命令");
    await act(async () => $$<HTMLButtonElement>(".tray-card__menu-row", islandCard()!)[2].click());
    check(calls.slice(-1)[0] === 'island_menu_action:{"action":"resize","id":null}', "调整大小走 island_menu_action");
    for (const [index, action] of [[3, "theme"], [4, "settings"]] as const) {
      await act(async () => $$<HTMLButtonElement>(".tray-card__menu-row", islandCard()!)[index].click());
      check(calls.slice(-1)[0] === `island_menu_action:{"action":"${action}","id":null}`, `右键菜单里的 ${action} 走 island_menu_action`);
    }
    if (savedSettingsBeforeIslandMenu === null) localStorage.removeItem(STORAGE_KEY);
    else localStorage.setItem(STORAGE_KEY, savedSettingsBeforeIslandMenu);
    window.dispatchEvent(new StorageEvent("storage", { key: STORAGE_KEY }));
    await act(async () => { await emit("tray-menu-open", null); });
    await settle();
    check(!islandCard() && card()?.dataset.layout === "entry", "再从托盘打开时换回托盘卡片");

    const longCommand = english ? "Refresh the weather for every saved city right now, including the ones far away" : "现在刷新所有保存过的城市的天气，连很远的那几个也一起刷新";
    windowState = { ...fx.state, commands: [{ id: "@ann/weather\nrefresh", name: longCommand }, { id: "@ann/pomodoro\nstart", name: english ? "Start a focus" : "开始专注" }] };
    for (const layout of TRAY_MENU_LAYOUTS) {
      await setLayout(layout);
      await openCard();
      await settle();
      const rows = $$<HTMLButtonElement>("[data-plugin-command]", card());
      const label = rows[0]?.querySelector("span");
      check(card().dataset.layout === layout && rows.length === 2 && rows[0].title === longCommand && label?.textContent === longCommand && label.scrollWidth > label.clientWidth && overflowing(card()).length === 0, `${layout}：插件声明进托盘的命令一行一个，长名字收成省略号、悬停看全名，不溢出卡片`);
      const group = $(`[role=group][aria-label="${english ? "Plugin commands" : "插件命令"}"]`, card());
      const inMenu = rows.every((row) => row.closest(".tray-card__menu"));
      check(inMenu && (layout === "compact" ? !group && rows[0] === $(".tray-card__menu > button", card()) : group?.contains(rows[0])), `${layout}：${layout === "compact" ? "精简型排在菜单最上面" : "单独一组，读屏读得出「插件命令」"}`);
    }
    const sent = actions().length;
    await act(async () => $$<HTMLButtonElement>("[data-plugin-command]", card())[1].click());
    check(actions().slice(sent).join() === 'tray_menu_action:{"action":"command","arg":"@ann/pomodoro\\nstart"}', "点托盘里的插件命令发 tray_menu_action command，带插件和命令");
    windowState = fx.state;
    await setLayout("entry");
    await openCard();
    await settle();
    check(!$("[data-plugin-command]", card()), "插件命令撤掉后卡片里那一组跟着消失");

    const label = (zh: string, en: string) => (english ? en : zh);
    const pomodoro = { plugin: "@ann/pomodoro", name: label("番茄钟", "Pomodoro"), card: { kind: "status" as const, title: label("专注", "Focus"), value: "12:30", caption: label("第 2 轮", "round 2"), tone: "accent" as const } };
    const longName = label("一个很长很长很长很长很长很长很长很长很长的文件名.iso", "A very long file name that keeps going past the edge of the card.iso");
    const items = [{ id: "a", title: longName, caption: "42%", action: { command: "pause", label: label("暂停", "Pause") } }, { id: "b", title: "notes.pdf", caption: null, action: null }];
    const downloads = { plugin: "@ann/downloads", name: label("下载", "Downloads"), card: { kind: "list" as const, title: null, items } };
    const controls = [{ id: "go", label: label("开始", "Start"), command: "start" }, { id: "stop", label: label("停止", "Stop"), command: "stop" }];
    const remote = { plugin: "@ann/remote", name: label("遥控", "Remote"), card: { kind: "controls" as const, title: null, controls } };
    windowState = { ...fx.state, cards: [pomodoro, downloads, remote] };
    const cardsShown = () => $$("[data-plugin-card]", card()).map((section) => section.getAttribute("data-plugin-card")).join();
    for (const layout of TRAY_MENU_LAYOUTS) {
      await setLayout(layout);
      await openCard();
      await settle();
      check(cardsShown() === "", `${layout}：新装插件的卡片默认不在托盘里`);
    }
    const turnOn = (value: string) => {
      localStorage.setItem(TRAY_PLUGIN_CARDS_KEY, value);
      window.dispatchEvent(new StorageEvent("storage", { key: TRAY_PLUGIN_CARDS_KEY }));
    };
    turnOn(JSON.stringify(["@ann/downloads", "@ann/pomodoro", "@ann/gone", "@ann/remote"]));
    for (const layout of TRAY_MENU_LAYOUTS) {
      await setLayout(layout);
      await openCard();
      await settle();
      check(card().dataset.layout === layout && cardsShown() === "@ann/downloads,@ann/pomodoro,@ann/remote", `${layout}：开了的插件卡片按开启的顺序出现，撤掉的不占位`);
      check($(".tray-pcard__value", card())?.textContent === "12:30" && $$("[data-plugin-card-command]", card()).length === 3, `${layout}：状态卡片画大数字，列表项和控制卡片的按钮都在`);
      check(overflowing(card()).length === 0 && $(".tray-pcards", card())!.getBoundingClientRect().height <= 232, `${layout}：长文件名收成省略号，卡片区不超过高度上限也不溢出`);
    }
    const sentCard = actions().length;
    const cardButton = (id: string) => $$<HTMLButtonElement>("[data-plugin-card-command]", card()).find((button) => button.dataset.pluginCardCommand === id)!;
    await act(async () => cardButton("@ann/downloads\npause").click());
    await act(async () => cardButton("@ann/remote\nstop").click());
    check(actions().slice(sentCard).join("|") === 'tray_menu_action:{"action":"command","arg":"@ann/downloads\\npause"}|tray_menu_action:{"action":"command","arg":"@ann/remote\\nstop"}', "点卡片上的按钮发 tray_menu_action command，带插件和它自己的命令");
    turnOn("not json");
    await openCard();
    await settle();
    check(cardsShown() === "", "开关数据坏了就当都没开");
    windowState = fx.state;
    await setLayout("entry");
    await openCard();
    await settle();

    restoreStorage();
    results.textContent = `${messages.join("\n")}\n\n全部 ${messages.length} 项检查通过。`;
    results.dataset.result = "passed";
  } catch (error) {
    restoreStorage();
    results.textContent = `${messages.join("\n")}\nFAIL ${String(error)}`;
    results.dataset.result = "failed";
  }
}

const results = document.getElementById("results")!;
if (automated) void runChecks();
else results.textContent = "演示：三版托盘卡片和一个接了 mock 的卡片窗口。加 ?test=1 运行检查；英文看 tray-menu-en.html。";
