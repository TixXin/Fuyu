import { invoke } from "@tauri-apps/api/core";
import { listen, type EventCallback } from "@tauri-apps/api/event";
import type { NativeError } from "../../../i18n/nativeError";

export type ReminderSnapshot = {
  revision: number;
  enabled: boolean;
  status: "disabled" | "waiting" | "listening" | "error" | "permissionRequired";
  pending: boolean;
  lastAttentionAt: number | null;
  error: NativeError | string | null;
  message: ChatMessage | null;
  items: ReminderItem[];
  exposeUi: boolean;
  exposeStatus: NativeError | string | null;
  hideTaskbarButton: boolean;
  watchContacts?: string[];
  watchAllowMentions?: boolean;
  accounts?: number;
};

export type ChatMessage = {
  chat: string;
  contact: string;
  preview: string;
  unread: number | null;
  at: number;
  account?: string | null;
};

export type PlainReason = "tray" | "unreadable" | "baseline" | "unchanged" | "muted" | "unread";

export type ReminderItem = {
  at: number;
  message: ChatMessage | null;
  reason: PlainReason | null;
  unread?: number | null;
  account?: string | null;
};

export type ReminderEvent = { snapshot: ReminderSnapshot; windowVisible: boolean };

export const WECHAT_REMINDER_CHANGED_EVENT = "wechat-reminder-changed";

export function setWeChatExposeUi(enabled: boolean) {
  return invoke<ReminderSnapshot>("set_wechat_expose_ui", { enabled });
}

export function setWeChatHideTaskbarButton(enabled: boolean) {
  return invoke<ReminderSnapshot>("set_wechat_hide_taskbar_button", { enabled });
}

export function setWeChatAutoClear(enabled: boolean) {
  return invoke<ReminderSnapshot>("set_wechat_auto_clear", { enabled });
}

export function setWeChatWatchFilter(contacts: string[], allowMentions: boolean) {
  return invoke<ReminderSnapshot>("set_wechat_watch_filter", { contacts, allowMentions });
}

export function clearWeChatReminders() {
  return invoke<ReminderSnapshot>("clear_wechat_reminders");
}

export function launchWeChat(chat?: string | null, account?: string | null) {
  return invoke("open_wechat", { chat: chat ?? null, account: account ?? null });
}

export function listenWeChatReminderChanged(handler: EventCallback<ReminderEvent>) {
  return listen<ReminderEvent>(WECHAT_REMINDER_CHANGED_EVENT, handler);
}
