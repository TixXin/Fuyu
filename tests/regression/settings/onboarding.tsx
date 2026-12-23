import { act, StrictMode } from "react";
import { createRoot } from "react-dom/client";
import { emit } from "@tauri-apps/api/event";
import { mockIPC, mockWindows } from "@tauri-apps/api/mocks";
import "../../../src/desktop/ui/styles/tokens.css";
import "../../../src/desktop/ui/styles/fonts.css";
import "../../../src/desktop/ui/styles/base.css";
import catalog from "../../../src/desktop/ui/features/builtins.json";
import { BUILTIN_PLUGINS_CHANGED, type BuiltinPlugin } from "../../../src/desktop/ui/features/plugin-kernel/api";
import { OnboardingWindow } from "../../../src/desktop/ui/windows/onboarding/OnboardingWindow";
import { setOnboardingLaunchMode } from "../../../src/desktop/ui/windows/onboarding/storage";
import { I18nProvider, LOCALE_STORAGE_KEY } from "../../../src/desktop/ui/i18n";
import { animationsDone, steady, until } from "../shared/pollUntil";
import { SAMPLE_QR, stubCommunityFetch } from "./onboardingFetch";
import { releaseNotesLoaded } from "./onboardingNotes";

const query = new URLSearchParams(location.search);
const automated = query.has("test");
Object.assign(globalThis, { isTauri: true, IS_REACT_ACT_ENVIRONMENT: automated });

stubCommunityFetch();

const commands: { command: string; args: Record<string, unknown> }[] = [];
let clipboard: Record<string, unknown> = { enabled: true, winV: false, shortcut: "Ctrl+Shift+W", shortcutEnabled: true };
let launchAtStartup = false;
let appVersion = "0.3.14-beta.1";
let marker = false;
let shelfItems: { id: string; addedAt: number }[] = [{ id: "earlier", addedAt: 1 }];
let builtins: BuiltinPlugin[] = catalog.plugins.map(({ id, kind }) => ({
  id,
  kind: kind === "essential" ? "essential" : "builtin",
  enabled: id !== "screenshot",
  background: [],
  config: id === "messages" ? { qq: true, wechat: true, mail: true } : {},
}));
const pluginOn = (id: string) => builtins.find((plugin) => plugin.id === id)?.enabled;
mockIPC((command, payload) => {
  const args = (payload ?? {}) as Record<string, unknown>;
  commands.push({ command, args });
  switch (command) {
    case "plugin:app|version": return appVersion;
    case "get_island_edge": return "top";
    case "get_island_top_tuck_clipped": return false;
    case "get_island_bottom_tuck_clipped": return false;
    case "get_island_taskbar": return { docked: false, placed: false, light: false };
    case "get_taskbar_layout": return [{ edge: "bottom" }];
    case "set_island_edge":
    case "preview_side_dock":
      return null;
    case "get_builtin_plugins": return builtins.map((plugin) => ({ ...plugin, config: { ...plugin.config } }));
    case "set_builtin_plugin_enabled":
      builtins = builtins.map((plugin) => (plugin.id === String(args.id) ? { ...plugin, enabled: Boolean(args.enabled) } : plugin));
      void emit(BUILTIN_PLUGINS_CHANGED, builtins.map((plugin) => ({ ...plugin, config: { ...plugin.config } })));
      return builtins.map((plugin) => ({ ...plugin, config: { ...plugin.config } }));
    case "set_builtin_plugin_config":
      builtins = builtins.map((plugin) => (plugin.id === String(args.id) ? { ...plugin, config: { ...plugin.config, [String(args.key)]: args.value } } : plugin));
      void emit(BUILTIN_PLUGINS_CHANGED, builtins.map((plugin) => ({ ...plugin, config: { ...plugin.config } })));
      return builtins.map((plugin) => ({ ...plugin, config: { ...plugin.config } }));
    case "get_clipboard_history": return { settings: clipboard, items: [] };
    case "set_clipboard_history_settings":
      clipboard = { ...clipboard, ...(args.settings as object) };
      return { settings: clipboard, items: [] };
    case "get_launch_at_startup": return launchAtStartup;
    case "set_launch_at_startup": launchAtStartup = Boolean(args.enabled); return null;
    case "get_file_shelf": return { items: shelfItems };
    case "get_agent_status": return { codex: { phase: "idle", updatedAt: 0 }, claudeCode: { phase: "idle", updatedAt: 0 }, updatedAt: 0, statusPath: "" };
    case "get_agent_remote_hosts": case "list_ssh_hosts": case "get_agent_custom_hosts": return [];
    case "get_reply_marker_state":
    case "set_reply_marker":
      if (command === "set_reply_marker") marker = Boolean(args.enabled);
      return { installed: marker, outdated: false, files: [], oldRules: [], content: "", remotes: [] };
    default: return null;
  }
}, { shouldMockEvents: true });
mockWindows("onboarding");
const islandEntries: { event: string; payload: unknown }[] = [];
type Invoke = (command: string, args?: unknown, options?: unknown) => Promise<unknown>;
const internals = (window as unknown as { __TAURI_INTERNALS__: { invoke: Invoke } }).__TAURI_INTERNALS__;
const mockedInvoke = internals.invoke;
internals.invoke = (command, args, options) => {
  if (command !== "open_island_entry") return mockedInvoke(command, args, options);
  islandEntries.push(args as { event: string; payload: unknown });
  return Promise.resolve(true);
};

const original = new Map(Object.entries(localStorage).filter(([key]) => key.startsWith("fuyu-")));
const restore = () => {
  for (const key of Object.keys(localStorage).filter((key) => key.startsWith("fuyu-"))) {
    if (!original.has(key)) localStorage.removeItem(key);
  }
  for (const [key, value] of original) localStorage.setItem(key, value);
};
window.addEventListener("beforeunload", restore);

localStorage.setItem(LOCALE_STORAGE_KEY, query.get("locale") === "en" ? "en" : "zh-CN");
localStorage.removeItem("fuyu-settings");
localStorage.removeItem("fuyu-onboarding-welcome");
localStorage.removeItem("fuyu-onboarding-demo");
localStorage.removeItem("fuyu-onboarding-bundle");
localStorage.removeItem("fuyu-onboarding-director");
localStorage.removeItem("fuyu-onboarding-mode");
localStorage.removeItem("fuyu-onboarding-guide-version");
localStorage.removeItem("fuyu-side-docks");
localStorage.removeItem("fuyu-island-pages");
if (query.has("light")) localStorage.setItem("fuyu-settings", JSON.stringify({ themeMode: "light" }));
document.body.style.background = "linear-gradient(135deg, #3a3f55, #6a5a7a 50%, #2b4a6a)";

const closed = { x: innerWidth / 2 - 130, y: 0, width: 260, height: 38, expanded: false };
const open = { x: innerWidth / 2 - 280, y: 0, width: 560, height: 380, expanded: true };
const placeIsland = (spot: typeof closed | null) => act(async () => { await emit("onboarding-island", spot); });

const root = createRoot(document.getElementById("root")!);
const mount = () => root.render(<StrictMode><I18nProvider><OnboardingWindow /></I18nProvider></StrictMode>);
const messages: string[] = [];
const check = (condition: unknown, message: string) => {
  if (!condition) throw new Error(message);
  messages.push(`PASS ${message}`);
};
const wait = (ms: number) => act(async () => { await new Promise((resolve) => setTimeout(resolve, ms)); });
const button = (label: string) => [...document.querySelectorAll<HTMLButtonElement>("button")].find((found) => found.textContent?.trim() === label);
const press = async (label: string) => {
  const target = button(label);
  if (!target) throw new Error(`Missing button ${label}`);
  await act(async () => { target.click(); });
  await wait(10);
};
const title = () => document.querySelector(".onboarding__title")?.textContent;
const card = () => document.querySelector<HTMLElement>(".onboarding__card")!;
const stored = () => JSON.parse(localStorage.getItem("fuyu-settings") ?? "{}") as Record<string, unknown>;
const stars = () => document.querySelectorAll(".play-act__task--done").length;
const welcome = () => JSON.parse(localStorage.getItem("fuyu-onboarding-welcome") ?? "{}") as { kind?: string };
const director = () => JSON.parse(localStorage.getItem("fuyu-onboarding-director") ?? "{}") as { action?: string; page?: string };

if (!automated) {
  appVersion = query.get("version") ?? appVersion;
  if (query.get("mode") === "whatsNew") setOnboardingLaunchMode("whatsNew", query.get("from") ?? "0.3.13");
  mount();
  setTimeout(() => void emit("onboarding-island", query.has("open") ? open : closed), 300);
  const target = Number(query.get("act") ?? 1);
  const advance = (left: number) => {
    if (left <= 0) return;
    const next = button("开始定制浮屿") ?? button("Customize Fuyu") ?? button("下一步") ?? button("Next");
    if (!next) {
      setTimeout(() => advance(left), 20);
      return;
    }
    next.click();
    setTimeout(() => advance(left - 1), 20);
  };
  advance(target - 1);
} else {
  try {
    await act(async () => { mount(); });
    await until(() => commands.some(({ command }) => command === "show_onboarding_window"));
    check(commands.some(({ command }) => command === "show_onboarding_window"), "The overlay is shown once the page has painted");
    check(welcome().kind === "hello", "The island is asked to say hello as the guide opens");
    check(JSON.parse(localStorage.getItem("fuyu-onboarding-demo") ?? "{}").until > Date.now(), "The island's demo runs while the guide is open");
    check(document.querySelector(".onboarding-spotlight--none") && document.querySelector(".onboarding__notice"), "Without an island the screen dims and the card says how to bring it back");

    await placeIsland(closed);
    const spotlight = document.querySelector<HTMLElement>(".onboarding-spotlight")!;
    check(!document.querySelector(".onboarding__notice") && parseFloat(spotlight.style.width) === closed.width + 16, "The spotlight lights up the real island");
    check(parseFloat(card().style.top) >= closed.height + 24, "The wide stage card sits comfortably below the island");
    check(title() === "你好，这就是浮屿" && !button("上一步") && button("稍后再说") && button("开始定制浮屿"), "Act 1 greets with a clear start button and non-ambiguous exit");
    check(Boolean(document.querySelector(".hello-act__emblem")) && Boolean(document.querySelector(".director-hud")), "Act 1 shows the Fuyu emblem and top-right auto-demo director HUD");
    check(document.querySelectorAll(".onboarding__dot").length === 5, "The main tour stays concise at 5 steps even while AI Agent is on");

    await until(() => Boolean(document.querySelector(".wechat-corner")));
    const cornerImg = document.querySelector<HTMLImageElement>(".wechat-corner__qr img");
    if (cornerImg) cornerImg.src = SAMPLE_QR;
    await act(async () => { document.querySelector<HTMLElement>(".wechat-corner")!.click(); });
    await wait(10);
    check(Boolean(document.querySelector(".wechat-lightbox")), "Clicking anywhere on the bottom-left WeChat card opens the centered large QR lightbox");
    await act(async () => { window.dispatchEvent(new KeyboardEvent("keydown", { key: "Escape" })); });
    await wait(10);
    check(!document.querySelector(".wechat-lightbox"), "Pressing Esc closes the QR lightbox first without closing onboarding");

    check(document.querySelectorAll("[data-director-group]").length === 3, "Act 1 exposes all three live demo groups (forms & docking, agent notices, panels)");
    await act(async () => { document.querySelector<HTMLButtonElement>('[data-director-scene="formPill"]')!.click(); });
    await wait(10);
    check(stored().islandForm === "pill", "Clicking Floating Pill in the director strip transforms the real island form");

    await act(async () => { document.querySelector<HTMLButtonElement>('[data-director-scene="dockRight"]')!.click(); });
    await wait(10);
    check(commands.some(({ command, args }) => command === "set_island_edge" && args.edge === "right"), "Clicking Dock Right drives real side-edge adsorption");

    await act(async () => { document.querySelector<HTMLButtonElement>('[data-director-scene="agentApproval"]')!.click(); });
    await until(() => islandEntries.some((sent) => sent.event === "agent-test-notice"));
    const noticeEmit = islandEntries.find((sent) => sent.event === "agent-test-notice");
    check((noticeEmit?.payload as { event?: string } | undefined)?.event === "approval", "Clicking an Agent notice scene triggers a real Agent test notice on the island");

    await act(async () => { document.querySelector<HTMLButtonElement>('[data-director-scene="sideSplit"]')!.click(); });
    await until(() => commands.some(({ command, args }) => command === "preview_side_dock" && args.edge === "right" && args.open === true));
    const sideSplitSaved = JSON.parse(localStorage.getItem("fuyu-side-docks") ?? "{}") as { left?: { enabled?: boolean }; right?: { enabled?: boolean } };
    check(sideSplitSaved.left?.enabled === true && sideSplitSaved.right?.enabled === true && Boolean(document.querySelector(".onboarding-spotlight--off")), "Clicking One-click Split in the live showcase enables both side-dock wings, previews them, and lifts the dark scrim");

    await act(async () => { document.querySelector<HTMLButtonElement>('[data-director-scene="agents"]')!.click(); });
    await until(() => director().action === "expand" && director().page === "agents");
    check(director().action === "expand" && director().page === "agents", "Clicking a panel scene clears notices and opens that page on the real island");

    await press("English");
    check(title() === "Hi, this is Fuyu" && button("Customize Fuyu"), "Picking English switches the guide at once");
    await press("简体中文");

    await press("开始定制浮屿");
    check(stored().islandForm === "top" && localStorage.getItem("fuyu-side-docks") === null, "Advancing out of Act 1 automatically restores both original island form and side-dock settings");
    check(title() === "选一种形态，捏成喜欢的样子" && Boolean(document.querySelector(".onboarding-spotlight--calm")), "Act 2 shapes island form, theme, jellyfish and motion with a calm spotlight");
    check(document.querySelectorAll("[data-island-form]").length === 7, "Act 2 exposes all 7 island forms including taskbar when available");
    await act(async () => { document.querySelector<HTMLButtonElement>('[data-island-form="pill"]')!.click(); });
    await wait(10);
    check(stored().islandForm === "pill", "Picking Floating Pill saves islandForm=pill to real settings");
    await act(async () => { document.querySelector<HTMLButtonElement>('[data-island-form="notch"]')!.click(); });
    await wait(10);
    check(stored().islandForm === "notch", "Picking Notch saves islandForm=notch to real settings");
    await act(async () => { document.querySelector<HTMLButtonElement>('[data-motion="pop"]')!.click(); });
    await wait(10);
    check(stored().islandMotion === "pop" && director().action === "expand", "Picking a motion saves it and triggers a live island motion showcase");
    await press("像素");
    check(stored().jellyfishStyle === "fine", "Switching jellyfish style updates real settings");
    await press("液态玻璃");
    check(stored().appearanceMode === "liquidGlass", "Picking liquid glass saves it for the real island");
    await press("纯色");
    check(stored().appearanceMode === "classic", "Going back to solid saves it for the real island");
    await press("浅色");
    check(stored().themeMode === "light" && document.querySelector(".onboarding--light"), "Picking light saves it and turns the card light");

    await act(async () => { document.querySelectorAll<HTMLButtonElement>(".onboarding__dot")[0].click(); });
    await wait(10);
    check(title() === "你好，这就是浮屿", "Clicking a completed progress chip jumps back to that step");
    await press("开始定制浮屿");
    await press("下一步");

    const body = document.querySelector<HTMLElement>(".onboarding__body")!;
    check(title() === "核心能力全景，按需装配" && body.scrollWidth <= body.clientWidth, "Act 3 fits the card's width");
    check(document.querySelector(".outfit-act__count")?.textContent === "已开启 10 / 11", "Act 3 displays all 11 built-in modules and how many are enabled");
    const persona = (at: number) => document.querySelector<HTMLButtonElement>(`.outfit-act__persona:nth-child(${at})`)!;
    await act(async () => { persona(4).click(); });
    await wait(20);
    check(pluginOn("music") === true && pluginOn("agents") === false && clipboard.enabled === false, "Answering Leisure updates real built-in plugin switches");
    await act(async () => { persona(4).click(); });
    await wait(20);
    check(pluginOn("agents") === true && clipboard.enabled === true, "Undoing the preset restores the previous modules");
    await press("在真岛打开这一页");
    check(director().action === "expand" && director().page === "agents", "Live capability preview opens the corresponding page on the real island");
    await act(async () => { document.querySelector<HTMLButtonElement>('[data-action="side-dock-split"]')!.click(); });
    await wait(20);
    const splitAfterOutfit = JSON.parse(localStorage.getItem("fuyu-side-docks") ?? "{}") as { left?: { enabled?: boolean }; right?: { enabled?: boolean } };
    check(splitAfterOutfit.left?.enabled === true && splitAfterOutfit.right?.enabled === true, "Act 3 one-click side-dock split offloads tools to left & right wings");
    await act(async () => { document.querySelector<HTMLButtonElement>('[data-action="side-dock-reset"]')!.click(); });
    await wait(20);
    check(localStorage.getItem("fuyu-side-docks") === null, "Clicking Move all to top cleanly resets side docks back to default");

    await placeIsland(open);
    await press("下一步");
    check(title() === "在真岛上试一下" && document.querySelectorAll(".play-act__task").length === 3 && button("跳过此步"), "Act 4 has three practice tasks and an explicit Skip step button");
    check(stars() === 0, "An island already open when practice begins earns nothing");
    await placeIsland(closed);
    await press("点击");
    check(stored().expandTrigger === "click", "The island can be set to open on click");
    await placeIsland(open);
    check(stars() === 1 && document.querySelector(".onboarding-spotlight--open"), "Opening the real island earns a star");
    await until(() => commands.some(({ command }) => command === "get_file_shelf"));
    shelfItems = [{ id: "dropped", addedAt: 2 }];
    await until(() => stars() === 2);
    check(stars() === 2, "A file landing on the shelf earns a star");
    await act(async () => { await emit("clipboard-popup-opened"); });
    await until(() => stars() === 3);
    check(stars() === 3 && document.querySelector(".onboarding__lead")?.textContent === "全部完成，你已经上手了。", "Opening the clipboard earns the final star");
    await act(async () => { document.querySelector<HTMLInputElement>("#onboarding-winv")!.click(); });
    await until(() => clipboard.winV === true);
    check(clipboard.winV === true, "Win+V is saved in the clipboard settings");
    await placeIsland(closed);

    await press("下一步");
    check(title() === "浮屿已就绪" && Boolean(document.querySelector(".release-act__summary")), "The summary act renders the configured form/motion/modules summary");
    check(document.querySelectorAll(".release-act__find-later li").length === 3, "The last act names three ways to change things later");
    check(Boolean(document.querySelector('[data-extension="agentSetup"]')), "Summary hub exposes the optional AI Agent setup extension when AI Agent is enabled");

    await act(async () => { document.querySelector<HTMLButtonElement>('[data-extension="agentSetup"]')!.click(); });
    await wait(20);
    check(document.querySelector("main")?.getAttribute("data-mode") === "setup" && Boolean(document.querySelector(".onboarding-spotlight--off")), "Opening AI Agent setup switches to the wide unobstructed workspace mode");
    check(title() === "选一种 Agent 会话布局" && document.querySelectorAll("[data-session-view]").length === 5, "Agent layout step shows visual cards for all 5 layouts");
    await act(async () => { document.querySelector<HTMLButtonElement>('[data-session-view="minimal"]')!.click(); });
    await wait(10);
    check(stored().agentSessionView === "minimal" && !document.querySelector("button[aria-label='卡片光效']"), "Picking minimal layout saves it and hides card effects");

    const roomy = { x: 385, y: 0, width: innerWidth - 770, height: innerHeight - 120, expanded: true };
    const cardRect = () => JSON.stringify(card().getBoundingClientRect());
    await placeIsland(roomy);
    await until(steady(cardRect, () => animationsDone(card())));
    const beside = card().getBoundingClientRect();
    const next = button("下一步")!.getBoundingClientRect();
    check(
      beside.width >= 340 && beside.width <= 345 && (beside.left >= roomy.x + roomy.width || beside.right <= roomy.x),
      "With the island open and little room, the setup card narrows beside the panel instead of under it",
    );
    check(next.left >= beside.left && next.right <= beside.right && next.bottom <= beside.bottom && next.top >= beside.top, "The narrowed card still shows the whole Next button");
    await placeIsland({ ...closed, x: roomy.x + roomy.width / 2 - 130 });
    await until(steady(cardRect, () => animationsDone(card())));
    const afterClose = card().getBoundingClientRect();
    check(afterClose.left === beside.left && afterClose.top === beside.top, "Closing the island does not move the setup card from beside the panel it saw open");
    await placeIsland(closed);
    await wait(20);

    await press("下一步");
    check(title() === "连上你的 AI 代理", "Agent connect step keeps SSH remotes, hooks and reply marker");
    await press("下一步");
    check(title() === "推送到手机", "Push step follows inside the setup workspace");
    await press("跳过此步");
    check(title() === "浮屿已就绪" && Boolean(document.querySelector(".release-act__done-badge")), "Returning from agent setup marks it as configured");

    const offer = (value: string | null) => act(async () => {
      if (value === null) localStorage.removeItem("fuyu-onboarding-bundle");
      else localStorage.setItem("fuyu-onboarding-bundle", value);
      window.dispatchEvent(new StorageEvent("storage", { key: "fuyu-onboarding-bundle" }));
    });
    const loc = (zh: string, en: string) => ({ "zh-CN": zh, en });
    const origins = () => [...document.querySelectorAll<HTMLElement>("[data-origin-option]")].map((item) => item.dataset.originOption).join();
    check(origins() === "sync,profile,offline,skip", "Without onboarding bundles in the index the guide still asks where you come from plus offline exits");
    await act(async () => { document.querySelector<HTMLButtonElement>('[data-origin-option="profile"]')!.click(); }); check(document.querySelector('[data-action="onboarding-profile-open"]')?.textContent === "选择配置包…", "Picking the profile option offers to choose a .fuyu-profile file");
    await act(async () => { document.querySelector<HTMLButtonElement>('[data-origin-option="sync"]')!.click(); }); check(Boolean(document.querySelector('[data-action="onboarding-sync-open"]')), "Picking the old-computer option offers the sync settings");
    const flow = { id: "pomodoro-flow", displayName: loc("番茄工作法", "Pomodoro flow"), description: loc("番茄钟、待办进度环和每日小结", "A timer, a to-do ring and a daily digest"), members: [{ name: "@fuyu/pomodoro", displayName: loc("番茄钟", "Pomodoro") }, { name: "@fuyu/todo-ring", displayName: loc("待办进度环", "To-do ring") }] };
    await offer(JSON.stringify(flow)); await wait(20);
    check(origins() === "sync,profile,bundles,offline,skip", "A single bundle stored by an older island still turns on the bundle option");
    const developer = { id: "persona-developer", displayName: loc("开发者", "Developer"), description: loc("看仓库的 issue、盯着 CPU 和内存、几个字母打开应用", "Repo issues, CPU and memory at a glance, open apps by typing"), members: [{ name: "@fuyu/github-issues", displayName: loc("GitHub Issues", "GitHub Issues") }, { name: "@fuyu/system-monitor", displayName: loc("系统监控", "System monitor") }, { name: "@fuyu/launcher", displayName: loc("应用启动台", "App launcher") }] };
    const ai = { id: "persona-ai", displayName: loc("AI 重度用户", "AI power user"), description: loc("在手机上回 AI 的会话和审批", "Answer AI sessions and approvals from your phone"), members: [{ name: "@fuyu/mobile-bridge", displayName: loc("手机远控", "Phone remote") }, { name: "@fuyu/system-monitor", displayName: loc("系统监控", "System monitor") }] };
    await offer(JSON.stringify([developer, flow, ai])); await wait(20);
    await act(async () => { document.querySelector<HTMLButtonElement>('[data-origin-option="bundles"]')!.click(); });
    const cards = () => [...document.querySelectorAll<HTMLButtonElement>("[data-onboarding-bundle]")];
    check(cards().map((item) => item.dataset.onboardingBundle).join() === "persona-developer,pomodoro-flow,persona-ai" && [...cards()[0].querySelectorAll(".release-act__member")].map((item) => item.textContent).join() === "GitHub Issues,系统监控,应用启动台", "Every onboarding bundle from the index is offered in index order, listing the plugins it installs");
    const install = () => document.querySelector<HTMLButtonElement>('[data-action="onboarding-bundle-install"]')!;
    const openMarket = () => document.querySelector<HTMLButtonElement>('[data-action="onboarding-bundle-open"]')!;
    check(install().disabled && install().textContent === "先选一个套装", "Nothing installs before a bundle is picked");
    for (const at of [0, 2, 1, 1]) await act(async () => { cards()[at].click(); });
    check(cards().map((item) => item.getAttribute("aria-pressed")).join() === "true,false,true" && install().textContent === "排队安装 2 个套装", "Bundles toggle on and off, and the button counts what is picked");
    const picker = document.querySelector<HTMLElement>(".origin-picker")!, room = picker.getBoundingClientRect();
    check(picker.scrollWidth <= picker.clientWidth && [...picker.querySelectorAll("button")].every((item) => { const box = item.getBoundingClientRect(); return box.left >= room.left - 0.5 && box.right <= room.right + 0.5; }), "The origin picker and its bundle cards fit the card's width");

    const closes = () => commands.filter(({ command }) => command.includes("close")).length;
    const opens = () => commands.filter(({ command }) => command === "open_settings_window").length;
    const before = { opens: opens(), closes: closes() };
    await act(async () => { install().click(); }); await wait(20);
    check(opens() === before.opens && closes() === before.closes && Boolean(document.querySelector("[data-onboarding-installer]")), "Installing bundles stays inside onboarding instead of jumping away to Settings");
    await act(async () => { openMarket().click(); }); await wait(20);
    check(Boolean(document.querySelector("[data-onboarding-close-confirm]")) && closes() === before.closes, "Leaving onboarding while installs are queued asks for confirmation first");
    await act(async () => { document.querySelector<HTMLButtonElement>('[data-action="onboarding-confirm-cancel-close"]')!.click(); }); await wait(20);
    const focus = JSON.parse(localStorage.getItem("fuyu-settings-focus") ?? "{}") as { section?: string; bundle?: string; marketBundles?: string[] };
    check(focus.section === "pluginMarket" && focus.bundle === "persona-developer" && focus.marketBundles?.join() === "persona-developer,persona-ai" && opens() === before.opens + 1 && closes() === before.closes + 1, "Confirming cancellation opens Settings on the plugin market with picked bundles and finishes onboarding");
    await offer(null); await act(async () => { root.unmount(); });
    await releaseNotesLoaded("0.3.13", appVersion); setOnboardingLaunchMode("whatsNew", "0.3.13");
    const whatsNewRoot = createRoot(document.getElementById("root")!);
    await act(async () => { whatsNewRoot.render(<StrictMode><I18nProvider><OnboardingWindow /></I18nProvider></StrictMode>); });
    await placeIsland(closed); await until(() => Boolean(document.querySelector(".whats-new__pill")));
    check(document.querySelector("main")?.getAttribute("data-mode") === "whatsNew", "What's New mode launches independently for upgraded users");
    check(Boolean(document.querySelector(".whats-new__pill")?.textContent?.includes("0.3.14")), "What's New displays the current version badge in the visual hero header");
    check(document.querySelectorAll(".whats-new__card").length >= 3 && document.querySelectorAll(".whats-new__tab").length >= 2, "What's New renders categorized Bento highlight cards and interactive topic filter tabs");
    const beforeDockMaxH = parseFloat(card().style.maxHeight);
    await act(async () => { await emit("onboarding-insets", { top: 38, bottom: 90, left: 0, right: 0 }); }); await wait(10);
    check(parseFloat(card().style.maxHeight) <= beforeDockMaxH - 80, "Safe insets from macOS Dock shrink card maxHeight so the footer stays clear of the Dock");
    await act(async () => { await emit("onboarding-insets", { top: 0, bottom: 0, left: 0, right: 0 }); }); await wait(10);
    check(Boolean(document.querySelector(".wechat-corner")), "Bottom-left WeChat community card is also available in What's New mode");
    const whatsNewImg = document.querySelector<HTMLImageElement>(".wechat-corner__qr img");
    if (whatsNewImg) whatsNewImg.src = SAMPLE_QR;
    await press("下一步");
    check(title() === "在真岛上试试新形态与左右侧翼" && document.querySelectorAll("[data-island-form]").length === 7, "Second What's New act lets upgraded users try live island forms and side-dock split");

    await act(async () => { whatsNewRoot.unmount(); });
    appVersion = "0.3.18-beta.2";
    await releaseNotesLoaded("0.3.17", appVersion); setOnboardingLaunchMode("whatsNew", "0.3.17");
    const spanRoot = createRoot(document.getElementById("root")!);
    await act(async () => { spanRoot.render(<StrictMode><I18nProvider><OnboardingWindow /></I18nProvider></StrictMode>); });
    await placeIsland(closed);
    const shown = () => [...document.querySelectorAll<HTMLElement>("[data-whats-new-release]")].map((node) => node.dataset.whatsNewRelease).join();
    await until(() => shown() !== "");
    check(shown() === "0.3.18-beta.2,0.3.18-beta.1", "Upgrading across versions lists every release since the last one seen, newest first");
    await act(async () => { document.querySelector<HTMLButtonElement>('[data-whats-new-tab="0.3.18-beta.1"]')!.click(); });
    check(shown() === "0.3.18-beta.1", "A version tab narrows the notes to that one release");
    check(Boolean(document.querySelector(".whats-new__next-hint")?.textContent?.includes("新加的")), "The footer points to the new settings on the next act");
    await press("下一步");
    await until(() => Boolean(document.querySelector("[data-whats-new-page]")));
    const pages = [...document.querySelectorAll<HTMLElement>("[data-whats-new-page]")].map((node) => node.dataset.whatsNewPage).sort().join();
    check(title() === "设置里新加了这些" && pages === "appearance,behavior,general,noticeCenter,pluginsV3,todos,translation", "The second act lists the settings added since the last version seen, by settings page");
    check(Boolean(document.querySelector(".side-dock-split")) && !document.querySelector("[data-island-form]"), "It offers the side-dock card because these notes change the wings, and leaves out the form picker they do not touch");
    const spanImg = document.querySelector<HTMLImageElement>(".wechat-corner__qr img");
    if (spanImg) spanImg.src = SAMPLE_QR;
    const beforeOpen = opens();
    await act(async () => { document.querySelector<HTMLButtonElement>('[data-action="whats-new-open-settings"]')!.click(); });
    await wait(20);
    check(opens() === beforeOpen + 1, "Open Settings on the new settings list opens the settings window");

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
