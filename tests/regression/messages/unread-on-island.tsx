import { act, StrictMode } from "react";
import { createRoot, type Root } from "react-dom/client";
import { emit } from "@tauri-apps/api/event";
import "../../../src/desktop/ui/styles/tokens.css";
import { switchOff } from "../plugin/builtinsOffMocks";
import { until } from "../shared/pollUntil";
import { IslandApp } from "../../../src/desktop/ui/windows/island/IslandApp";
import "../../../src/desktop/ui/features/messages/Messages";
import { QQ_NOTIFICATIONS_CHANGED_EVENT, type QQNotificationSnapshot } from "../../../src/desktop/ui/features/messages/qq-notifications/api";
import { WECHAT_REMINDER_CHANGED_EVENT, type ReminderSnapshot } from "../../../src/desktop/ui/features/messages/wechat/api";
import { HANDLED_KEY, UNREAD_TIP_KEY } from "../../../src/desktop/ui/features/messages/feed/storage";
import { setMessageLayout } from "../../../src/desktop/ui/features/messages/plugin/useSourceSwitches";
import { COLLAPSED_ITEMS_KEY, isCollapsedItemHidden, loadCollapsedPlacements, placeCollapsedItem, saveCollapsedPlacements } from "../../../src/desktop/ui/lib/settings/collapsedItems";
import { I18nProvider, LOCALE_STORAGE_KEY, type LocaleCode } from "../../../src/desktop/ui/i18n";

Object.assign(globalThis, { isTauri: true, IS_REACT_ACT_ENVIRONMENT: true });
const params = new URLSearchParams(location.search);
const show = params.get("show");
const original = new Map(Object.entries(localStorage).filter(([key]) => key.startsWith("fuyu-")));
const restore = () => {
  for (const key of Object.keys(localStorage).filter((key) => key.startsWith("fuyu-"))) localStorage.removeItem(key);
  for (const [key, value] of original) localStorage.setItem(key, value);
};
window.addEventListener("beforeunload", restore);
for (const key of original.keys()) localStorage.removeItem(key);
localStorage.setItem("fuyu-save-directory", "");
localStorage.setItem("fuyu-qq-notification-access-requested", "true");
localStorage.setItem(LOCALE_STORAGE_KEY, (params.get("lang") ?? "zh-CN") as LocaleCode);
localStorage.setItem("fuyu-settings", JSON.stringify({ expandTrigger: "click", themeMode: params.get("theme") ?? "dark", ...(params.has("panel") ? { panelWidth: Number(params.get("panel")) } : {}) }));

const results = document.getElementById("results")!;
const messages: string[] = [];
const check = (condition: unknown, message: string) => {
  if (!condition) throw new Error(message);
  messages.push(`PASS ${message}`);
};
const $ = <T extends HTMLElement = HTMLElement>(selector: string) => document.querySelector<T>(`#root ${selector}`);
const click = (element: HTMLElement | null) => act(async () => { element?.click(); });
const settle = (ms: number) => act(async () => { await new Promise((resolve) => setTimeout(resolve, ms)); });

let root: Root | null = null;
const mount = async () => {
  await act(async () => {
    root = createRoot(document.getElementById("root")!);
    root.render(<StrictMode><I18nProvider><IslandApp /></I18nProvider></StrictMode>);
  });
  await until(() => $(".island--collapsed"), 5_000);
  await settle(300);
};
const restart = async () => {
  await act(async () => { root?.unmount(); });
  await mount();
};

let revision = 1_000;
const start = Date.now() - 60_000;
const SENDERS = ["设计组", "小林", "项目群"];
const qq = (count: number): QQNotificationSnapshot => ({
  revision: ++revision, enabled: true, status: "listening", error: null,
  items: Array.from({ length: count }, (_, index) => ({ id: `q${count - index}`, title: SENDERS[index % 3], body: "明天的稿子看一下", createdAt: start + (count - index) * 1_000 })),
});
const wechat = (count: number, enabled = true): ReminderSnapshot => ({
  revision: ++revision, enabled, status: "listening", pending: count > 0, lastAttentionAt: count > 0 ? start + 30_000 : null, error: null, message: null,
  items: Array.from({ length: count }, (_, index) => ({ at: start + 30_000 + (count - index) * 1_000, message: null, reason: "tray" as const })),
  exposeUi: false, exposeStatus: null, hideTaskbarButton: false,
});
const sendQQ = (count: number) => act(async () => { await emit(QQ_NOTIFICATIONS_CHANGED_EVENT, { snapshot: qq(count), newestId: null, windowVisible: true }); });
const sendWeChat = (count: number) => act(async () => { await emit(WECHAT_REMINDER_CHANGED_EVENT, { snapshot: wechat(count), windowVisible: true }); });

const bell = () => $(".island-message-button:not(.island-message-button--compact)");
const bellDot = () => bell()?.querySelector(".island-message-button__dot");
const expand = async () => {
  await click($(".island--collapsed .island__toggle") ?? $(".island--collapsed .island__collapsed"));
  await until(() => $(".island--expanded"), 3_000);
};
const collapse = async () => {
  await click($(".island__collapse-target"));
  await until(() => $(".island--collapsed"), 3_000);
};

async function checkBell() {
  await expand();
  check(bell() && !bellDot(), "The bell has no dot with nothing unread");
  await sendQQ(2);
  await sendWeChat(1);
  check(bellDot() && bell()!.getAttribute("aria-label")!.includes("2"), "New chat messages light the bell");
  await click(bell());
  check(await until(() => $(".inbox-layout__read-all"), 5_000), "The bell opens the message page");
  await click($(".inbox-layout__read-all"));
  check(!bellDot(), "Marking everything read on the page puts the bell out at once");
  check(JSON.parse(localStorage.getItem(HANDLED_KEY)!).length === 3, "The marks are kept under the same key as before");
  await sendQQ(3);
  check(bellDot(), "The next message lights it again");
  localStorage.setItem(HANDLED_KEY, JSON.stringify([...JSON.parse(localStorage.getItem(HANDLED_KEY)!), "qq:q3"]));
  await act(async () => { window.dispatchEvent(new StorageEvent("storage", { key: HANDLED_KEY, newValue: localStorage.getItem(HANDLED_KEY) })); });
  check(!bellDot(), "A mark made in another window counts here too");
}

const item = () => $(".island-unread");
const icon = () => item()?.querySelector(".message-brand-icon")?.className ?? "";
const tip = () => $(".unread-item-tip");

async function checkTipAndItem() {
  await click(bell());
  check(await until(tip, 3_000), "Someone with chat messages and no unread item is told about it on the message page");
  await collapse();
  check(!item(), "The item is not on the island until it is added");
  await expand();
  await click(tip()!.querySelector(".unread-item-tip__add"));
  check(!tip() && !isCollapsedItemHidden(loadCollapsedPlacements(), "unread"), "One press puts it on the island and takes the tip away");
  await collapse();
  check(!item(), "It takes no room with nothing unread");
  await sendQQ(4);
  check(await until(item, 2_000) && item()!.textContent === "1" && icon().includes("--qq"), "A new QQ message shows QQ and the count");
  await sendWeChat(3);
  check(item()!.textContent === "3" && icon().includes("--wechat"), "A newer WeChat reminder takes the icon and adds to the count");
  check(![...SENDERS, "稿子"].some((word) => item()!.outerHTML.includes(word)) && item()!.getAttribute("aria-label") === "3 条未读", "No sender and no text on the item");
  await click(item());
  check(await until(() => $(".island--expanded .feed-shell"), 3_000), "A press opens the message page");
  check(!tip(), "The tip stays away afterwards");
  await click($(".inbox-layout__read-all"));
  await collapse();
  check(!item(), "It leaves once everything is marked read");
  await sendWeChat(5);
  check(item()?.textContent === "2", "…and comes back with the next ones");
  await act(async () => { await emit(WECHAT_REMINDER_CHANGED_EVENT, { snapshot: { ...wechat(0, false), status: "disabled" }, windowVisible: true }); });
  check(!item(), "A source that is switched off does not count");
}

async function checkTipClosed() {
  localStorage.removeItem(UNREAD_TIP_KEY);
  saveCollapsedPlacements([]);
  await restart();
  await sendQQ(6);
  await expand();
  await click(bell());
  check(await until(tip, 5_000), "The tip shows for someone who never answered it");
  await click(tip()!.querySelector(".unread-item-tip__close"));
  check(!tip() && loadCollapsedPlacements().length === 0, "Closing it changes nothing on the island");
  await restart();
  await sendQQ(7);
  await expand();
  await click(bell());
  await until(() => $(".feed-shell"), 5_000);
  await settle(300);
  check($(".feed-shell") && !tip(), "…and it does not come back after a restart");
}

await switchOff([]);
await setMessageLayout("inbox");
await mount();
if (show === null) {
  try {
    await checkBell();
    await checkTipAndItem();
    await checkTipClosed();
    await restart();
    messages.push("ALL PASS");
    document.documentElement.dataset.testResult = "passed";
  } catch (error) {
    messages.push(`FAIL ${String(error)}`);
    document.documentElement.dataset.testResult = "failed";
    console.error(error);
  } finally {
    results.textContent = messages.join("\n");
  }
} else {
  if (show !== "tip") saveCollapsedPlacements(placeCollapsedItem([], "unread"));
  await act(async () => { window.dispatchEvent(new StorageEvent("storage", { key: COLLAPSED_ITEMS_KEY })); });
  await sendQQ(Number(params.get("qq") ?? 2));
  await sendWeChat(Number(params.get("wechat") ?? 1));
  if (show === "tip") {
    await expand();
    await click(bell());
  }
}
