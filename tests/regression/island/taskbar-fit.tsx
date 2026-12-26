import { act, StrictMode } from "react";
import { createRoot } from "react-dom/client";
import { emit } from "@tauri-apps/api/event";
import "../../../src/desktop/ui/styles/tokens.css";
import { switchOff } from "../plugin/builtinsOffMocks";
import { until } from "../shared/pollUntil";
import { IslandApp } from "../../../src/desktop/ui/windows/island/IslandApp";
import { CAPS_LOCK_EVENT } from "../../../src/desktop/ui/features/caps-lock/api";
import { QQ_NOTIFICATIONS_CHANGED_EVENT } from "../../../src/desktop/ui/features/messages/qq-notifications/api";
import { WECHAT_REMINDER_CHANGED_EVENT } from "../../../src/desktop/ui/features/messages/wechat/api";
import { islandContributions } from "../../../src/desktop/ui/features/plugin-kernel/useIslandContributions";
import { COLLAPSED_GESTURES_KEY } from "../../../src/desktop/ui/lib/collapsed-gestures/storage";
import { COLLAPSED_ITEMS_KEY, saveCollapsedPlacements } from "../../../src/desktop/ui/lib/settings/collapsedItems";
import { I18nProvider, LOCALE_STORAGE_KEY, type LocaleCode } from "../../../src/desktop/ui/i18n";
import type { IslandTaskbar } from "../../../src/desktop/ui/lib/settings/api";

Object.assign(globalThis, { isTauri: true, IS_REACT_ACT_ENVIRONMENT: true });
const params = new URLSearchParams(location.search);
const original = new Map(Object.entries(localStorage).filter(([key]) => key.startsWith("fuyu-")));
window.addEventListener("beforeunload", () => {
  for (const key of Object.keys(localStorage).filter((key) => key.startsWith("fuyu-"))) localStorage.removeItem(key);
  for (const [key, value] of original) localStorage.setItem(key, value);
});
for (const key of original.keys()) localStorage.removeItem(key);
localStorage.setItem("fuyu-save-directory", "");
localStorage.setItem(LOCALE_STORAGE_KEY, (params.get("lang") ?? "zh-CN") as LocaleCode);
localStorage.setItem("fuyu-qq-notification-access-requested", "true");
const SETTINGS = { expandTrigger: "click", themeMode: "dark", showTitle: true, taskbarLook: "theme" };
localStorage.setItem("fuyu-settings", JSON.stringify(SETTINGS));

localStorage.setItem(COLLAPSED_GESTURES_KEY, JSON.stringify({ wheelUp: "volume-up", middleClick: "volume-up" }));

type Invoke = (command: string, args?: unknown, options?: unknown) => Promise<unknown>;
const internals = (window as unknown as { __TAURI_INTERNALS__: { invoke: Invoke } }).__TAURI_INTERNALS__;
const invoke = internals.invoke;
const calls: string[] = [];
internals.invoke = (command, args, options) => {
  calls.push(command);
  if (command === "get_system_levels") return Promise.resolve({ volume: 0.5, muted: false, brightness: null });
  return invoke(command, args, options);
};
const called = async (command: string, run: () => void | Promise<void>) => {
  calls.length = 0;
  await act(async () => { await run(); });
  return until(() => calls.includes(command), 3_000);
};

const results = document.getElementById("results")!;
const messages: string[] = [];
const check = (condition: unknown, message: string) => {
  if (!condition) throw new Error(message);
  messages.push(`PASS ${message}`);
};
const $ = <T extends HTMLElement = HTMLElement>(selector: string) => document.querySelector<T>(`#root ${selector}`);
const bar = () => $(".island__collapsed");
const width = () => bar()?.offsetWidth ?? 0;
const icon = () => $(".island__taskbar-icon");
const shows = () => icon()?.dataset.shows;
const panelOpen = () => $(".island-taskbar-panel--open .island--expanded");
const escape = () => act(async () => { window.dispatchEvent(new KeyboardEvent("keydown", { key: "Escape", bubbles: true })); });
const onTaskbar = (next: Partial<IslandTaskbar>) => act(async () => {
  await emit("island-taskbar-changed", { docked: true, placed: true, reason: null, light: false, lift: 49, roomLeft: 900, roomRight: 900, room: 0, iconOnly: false, ...next });
});
const room = (value: number) => onTaskbar({ room: value });

async function checkFit() {
  await room(900);
  check(await until(() => !icon() && width() >= 280, 3_000), `有空位时是整条（${width()}）`);
  const whole = width();
  await room(200);
  check(await until(() => width() > 0 && width() <= 200, 3_000) && !icon(), `空位只有 200 时收起条收窄到放得下（${width()}）`);
  check([...bar()!.children].every((child) => child.getBoundingClientRect().right <= bar()!.getBoundingClientRect().right + 0.5), "收窄后内容都在收起条里");
  await room(90);
  check(await until(icon, 3_000) && width() === 44, `再放不下就缩成一个图标大小的入口（${width()}）`);
  check(shows() === "light" && icon()!.querySelector(".island__mark-light, .island__pulse") && icon()!.textContent === "", "入口里只有状态灯那一格");
  check(Boolean(icon()!.getAttribute("aria-label")), "入口有给读屏的名字");
  await room(170);
  check(icon(), "空位刚过界时不变回整条");
  await act(async () => { icon()!.click(); });
  check(await until(panelOpen, 5_000) && icon(), "点图标展开面板，图标留在任务栏里");
  await room(900);
  await escape();
  check(await until(() => !icon() && width() === whole, 5_000), `有空位后自动变回原来那么宽（${width()}）`);
  await room(90);
  await until(icon, 3_000);
  await onTaskbar({ placed: false, reason: "noRoom", lift: 0 });
  check(await until(() => !icon() && width() === whole, 3_000), "连图标都放不下、改贴底边时是整条");
}

let revision = 1_000;
const sendWeChat = () => act(async () => {
  const at = Date.now();
  await emit(WECHAT_REMINDER_CHANGED_EVENT, {
    snapshot: { revision: ++revision, enabled: true, status: "listening", pending: true, lastAttentionAt: at, error: null, message: null, items: [{ at, message: null, reason: "tray" }], exposeUi: false, exposeStatus: null, hideTaskbarButton: false },
    windowVisible: true,
  });
});
const sendQQ = () => act(async () => {
  const id = `q${++revision}`;
  await emit(QQ_NOTIFICATIONS_CHANGED_EVENT, {
    snapshot: { revision, enabled: true, status: "listening", error: null, items: [{ id, title: "小林", body: "明天的稿子看一下", createdAt: Date.now() }] },
    newestId: id, windowVisible: true,
  });
});
const clearQQ = () => act(async () => {
  await emit(QQ_NOTIFICATIONS_CHANGED_EVENT, { snapshot: { revision: ++revision, enabled: true, status: "listening", error: null, items: [] }, newestId: null, windowVisible: true });
});
const store = (patch: object) => act(async () => {
  localStorage.setItem("fuyu-settings", JSON.stringify({ ...SETTINGS, ...patch }));
  window.dispatchEvent(new StorageEvent("storage", { key: "fuyu-settings", newValue: localStorage.getItem("fuyu-settings") }));
});
const choose = (messageBarContent: string) => store({ messageBarContent });
const text = () => $(".island__collapsed .island-message-preview");
const icons = () => [...(bar()?.querySelectorAll(".message-bar-icons .message-brand-icon") ?? [])].map((image) => /message-brand-icon--(\w+)/.exec(image.className)?.[1]).join();

const pointer = (type: string, x: number) => icon()!.dispatchEvent(new PointerEvent(type, { bubbles: true, button: 0, pointerId: 1, clientX: x, clientY: 10, screenX: x, screenY: 10 }));
const wheel = (target: HTMLElement) => target.dispatchEvent(new WheelEvent("wheel", { bubbles: true, cancelable: true, deltaY: -120 }));

async function checkIconHandles() {
  await room(900);
  await until(() => !icon(), 3_000);
  const shared = bar();
  await room(90);
  await until(icon, 3_000);
  check(await called("island_menu_open", () => { icon()!.dispatchEvent(new MouseEvent("contextmenu", { bubbles: true, cancelable: true })); }), "图标上右键有收起条的菜单");
  check(await called("get_system_levels", () => { icon()!.dispatchEvent(new MouseEvent("auxclick", { bubbles: true, cancelable: true, button: 1 })); }), "图标上中键手势照常");
  check(await called("get_system_levels", () => { wheel(icon()!); }), "图标上滚轮手势照常");
  check(await called("start_island_drag", () => { pointer("pointerdown", 10); pointer("pointermove", 30); }), "按住图标能把岛拖走");
  await act(async () => { pointer("pointerup", 30); icon()!.dispatchEvent(new MouseEvent("click", { bubbles: true, detail: 1 })); });
  check(!panelOpen(), "拖完松手不算点击");
  const handle = $(".island-taskbar-handle")!;
  handle.style.display = "block";
  check(handle.offsetWidth === 5, `图标样子下拖动把手收窄（${handle.offsetWidth}）`);
  handle.style.display = "";
  await room(900);
  check(await until(() => !icon(), 3_000) && bar() === shared, "图标和整条是同一个外层元素");
  await new Promise((resolve) => setTimeout(resolve, 600));
  check(await called("get_system_levels", () => { wheel(bar()!); }), "变回整条后滚轮手势还在");
}

async function checkIconNotices() {
  await room(90);
  await until(icon, 3_000);
  await sendQQ();
  check(await until(() => shows() === "preview" && icon()!.querySelector(".message-brand-icon--qq"), 3_000), "缩成图标时来消息，图标换成来源的图标");
  check(icon()!.getAttribute("aria-label")?.includes("小林"), "图标的名字说出是谁发来的");
  check(await called("open_qq", () => { pointer("pointerdown", 10); pointer("pointerup", 10); icon()!.click(); }) && !panelOpen(), "点它打开那条消息，不是首页");
  await clearQQ();
  check(await until(() => shows() === "light", 12_000), "消息过去后变回状态灯");
  await act(async () => { await emit(CAPS_LOCK_EVENT, { on: true, source: "key" }); });
  check(await until(() => shows() === "alert" && icon()!.querySelector("svg"), 3_000), "大写锁定这类提醒也换成自己的图标");
  check(icon()!.querySelector("[role=status]")?.getAttribute("aria-label"), "提醒的文字留给读屏");
  check(await until(() => shows() === "light", 5_000), "提醒过去后变回状态灯");
  await act(async () => { islandContributions.set("test", "quit", [{ kind: "notice", item: "quit-guard" }]); });
  const clip = await until(() => $(".island__taskbar-icon-clip"), 3_000);
  check(shows() === "notice" && clip && clip.offsetWidth === 16 && clip.querySelector("svg")!.getBoundingClientRect().right <= clip.getBoundingClientRect().right + 0.5, "退出确认这类一行提示只露出它的图标");
  await act(async () => { islandContributions.remove("test", "quit"); });
  await act(async () => { islandContributions.set("test", "peek", [{ kind: "line", item: "translation.peek", priority: 70, always: true, bare: true, drop: true, label: "译文" }]); });
  check(await until(() => shows() === "peek", 3_000) && icon()!.getAttribute("aria-label") === "译文", "一行译文也换成图标，名字是译文");
  await act(async () => { islandContributions.remove("test", "peek"); });
}

const hideItems = (ids: string[]) => act(async () => {
  saveCollapsedPlacements(ids.map((id) => ({ id, zone: "right", hidden: true })));
  window.dispatchEvent(new StorageEvent("storage", { key: COLLAPSED_ITEMS_KEY, newValue: localStorage.getItem(COLLAPSED_ITEMS_KEY) }));
});

async function checkShortBar() {
  await hideItems(["usage:claudeCode", "device-use", "center"]);
  await act(async () => { await emit(CAPS_LOCK_EVENT, { on: false, source: "wake" }); });
  await store({ showTitle: false, showCollapsedText: false, collapsedShowQuietButton: false });
  await room(900);
  check(await until(() => !icon() && width() > 72 && width() < 150, 5_000), `关掉文字后是短条（${width()}）`);
  const short = width();
  await room(short - 10);
  check(await until(icon, 3_000), "比短条还窄时缩成图标");
  await room(short + 12);
  check(icon(), "空位刚过短条的宽度时不变回来");
  await room(short + 26);
  check(await until(() => !icon() && width() === short, 3_000), `多出 24 就变回短条，不用等到 184（${short} → 空位 ${short + 26}）`);
  await act(async () => { await new Promise((resolve) => setTimeout(resolve, 300)); });
  check(!icon() && width() === short, "变回来后停在短条，不来回跳");
  await hideItems([]);
  await store({});
  await until(() => width() >= 280, 3_000);
}

async function checkMessageIcons() {
  const quiet = width();
  const summary = $(".island__collapsed .island__summary")!.textContent!;
  await sendWeChat();
  check(await until(text, 3_000) && icons() === "", "没改过设置、岛不在任务栏上时，新消息照旧是图标加内容");
  await room(900);
  check(await until(() => icons() === "wechat" && !text(), 3_000), "岛在任务栏上时只剩微信图标，没有文字");
  check(await until(() => width() <= quiet + 48, 3_000) && summary !== "" && $(".island__collapsed .island__summary")!.textContent === summary, `收起条只多出图标那一点，原来的「${summary}」还在（${quiet} → ${width()}）`);
  await sendQQ();
  check(await until(() => icons() === "qq,wechat", 3_000), `第二个来源的图标并排，新的在前（${icons()}）`);
  check(!bar()!.textContent!.includes("稿子"), "只显示图标时收起条上没有消息内容");
  await choose("full");
  check(await until(() => text()?.textContent?.includes("稿子"), 3_000) && icons() === "", "选了「图标和内容」后任务栏上也显示内容");
  await onTaskbar({ docked: false, placed: false, lift: 0 });
  await choose("icon");
  check(await until(() => icons() === "qq,wechat" && !text(), 3_000), "选了「只显示图标」后不在任务栏上也只显示图标");
}

await switchOff([]);
await act(async () => {
  createRoot(document.getElementById("root")!).render(<StrictMode><I18nProvider><IslandApp /></I18nProvider></StrictMode>);
});
await until(() => $(".island--collapsed"), 5_000);
if (params.has("room")) {
  await room(Number(params.get("room")));
  if (params.has("message")) {
    await sendWeChat();
    await sendQQ();
  }
} else {
  try {
    await checkFit();
    await checkIconHandles();
    await checkIconNotices();
    await checkShortBar();
    await onTaskbar({ docked: false, placed: false, lift: 0 });
    await checkMessageIcons();
    messages.push("ALL PASS");
    document.documentElement.dataset.testResult = "passed";
  } catch (error) {
    messages.push(`FAIL ${String(error)}`);
    document.documentElement.dataset.testResult = "failed";
    console.error(error);
  } finally {
    results.textContent = messages.join("\n");
  }
}
