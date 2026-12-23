import { act, StrictMode } from "react";
import { createRoot } from "react-dom/client";
import { emit } from "@tauri-apps/api/event";
import "../../../src/desktop/ui/styles/tokens.css";
import { switchOff } from "../plugin/builtinsOffMocks";
import { until } from "../shared/pollUntil";
import { IslandApp } from "../../../src/desktop/ui/windows/island/IslandApp";
import { QQ_NOTIFICATIONS_CHANGED_EVENT, type QQNotificationSnapshot } from "../../../src/desktop/ui/features/messages/qq-notifications/api";
import { WECHAT_REMINDER_CHANGED_EVENT, type ReminderSnapshot } from "../../../src/desktop/ui/features/messages/wechat/api";
import { HANDLED_KEY } from "../../../src/desktop/ui/features/messages/feed/storage";
import { setMessageLayout } from "../../../src/desktop/ui/features/messages/plugin/useSourceSwitches";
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
localStorage.setItem("fuyu-settings", JSON.stringify({ expandTrigger: "click", themeMode: params.get("theme") ?? "dark" }));

const results = document.getElementById("results")!;
const messages: string[] = [];
const check = (condition: unknown, message: string) => {
  if (!condition) throw new Error(message);
  messages.push(`PASS ${message}`);
};
const $ = <T extends HTMLElement = HTMLElement>(selector: string) => document.querySelector<T>(`#root ${selector}`);
const click = (element: HTMLElement | null) => act(async () => { element?.click(); });
const settle = (ms: number) => act(async () => { await new Promise((resolve) => setTimeout(resolve, ms)); });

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

await switchOff([]);
await setMessageLayout("inbox");
await act(async () => { createRoot(document.getElementById("root")!).render(<StrictMode><I18nProvider><IslandApp /></I18nProvider></StrictMode>); });
await until(() => $(".island--collapsed"), 5_000);
await settle(300);
if (show === null) {
  try {
    await checkBell();
    await collapse();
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
  await sendQQ(Number(params.get("qq") ?? 2));
  await sendWeChat(Number(params.get("wechat") ?? 1));
  if (show === "page") {
    await expand();
    await click(bell());
  }
}
