import { normalizeWatchContacts } from "./watchFilter.ts";

export const ENABLED_KEY = "fuyu-wechat-reminders-enabled";

export const EXPOSE_UI_KEY = "fuyu-wechat-expose-ui";

export function isWeChatExposeUiEnabled() {
  return window.localStorage.getItem(EXPOSE_UI_KEY) === "true";
}

export function saveWeChatExposeUiEnabled(enabled: boolean) {
  window.localStorage.setItem(EXPOSE_UI_KEY, String(enabled));
}

export const HIDE_TASKBAR_BUTTON_KEY = "fuyu-wechat-hide-taskbar-button";

export function isWeChatHideTaskbarButtonEnabled() {
  return window.localStorage.getItem(HIDE_TASKBAR_BUTTON_KEY) !== "false";
}

export function saveWeChatHideTaskbarButtonEnabled(enabled: boolean) {
  window.localStorage.setItem(HIDE_TASKBAR_BUTTON_KEY, String(enabled));
}

export const WATCH_CONTACTS_KEY = "fuyu-wechat-watch-contacts";

export function loadWeChatWatchContacts(): string[] {
  try {
    const raw = window.localStorage.getItem(WATCH_CONTACTS_KEY);
    if (!raw) return [];
    return normalizeWatchContacts(JSON.parse(raw));
  } catch {
    return [];
  }
}

export function saveWeChatWatchContacts(contacts: readonly string[]) {
  const normalized = normalizeWatchContacts(contacts);
  window.localStorage.setItem(WATCH_CONTACTS_KEY, JSON.stringify(normalized));
}

export const WATCH_ALLOW_MENTIONS_KEY = "fuyu-wechat-watch-allow-mentions";

export function isWeChatWatchAllowMentionsEnabled() {
  return window.localStorage.getItem(WATCH_ALLOW_MENTIONS_KEY) !== "false";
}

export function saveWeChatWatchAllowMentionsEnabled(enabled: boolean) {
  window.localStorage.setItem(WATCH_ALLOW_MENTIONS_KEY, String(enabled));
}

export function isWeChatRemindersEnabled() {
  return window.localStorage.getItem(ENABLED_KEY) !== "false";
}

export function saveWeChatRemindersEnabled(enabled: boolean) {
  window.localStorage.setItem(ENABLED_KEY, String(enabled));
}

export const AUTO_CLEAR_KEY = "fuyu-wechat-auto-clear";

export function isWeChatAutoClearEnabled() {
  return window.localStorage.getItem(AUTO_CLEAR_KEY) !== "false";
}
