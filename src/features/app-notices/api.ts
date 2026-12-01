import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import type { NativeError } from "../../i18n/nativeError";

export const APP_NOTICES_ARRIVED_EVENT = "app-notices-arrived";
export const APP_NOTICES_CHANGED_EVENT = "app-notices-changed";

export type AppNoticesStatus = "disabled" | "waiting" | "listening" | "permissionDenied" | "permissionRequired" | "error";

export type NoticeApp = { id: string; name: string; coveredBy: string | null };

export type AppNoticesState = {
  status: AppNoticesStatus;
  error: NativeError | null;
  apps: NoticeApp[];
};

export type AppNotice = {
  id: string;
  appId: string;
  appName: string;
  title: string;
  body: string;
  createdAt: number;
  icon: string | null;
};

export function getAppNoticesState() {
  return invoke<AppNoticesState>("get_app_notices_state");
}

export function requestAppNoticesAccess() {
  return invoke<string>("request_app_notices_access");
}

export function openAppNoticesSettings(access: boolean) {
  return invoke<void>("open_app_notices_settings", { access });
}

export function openNoticeApp(id: string) {
  return invoke<void>("open_notice_app", { id });
}

export function listenAppNoticeArrived(handler: (notice: AppNotice) => void) {
  return listen<AppNotice>(APP_NOTICES_ARRIVED_EVENT, (event) => handler(event.payload));
}

export function listenAppNoticesChanged(handler: (state: AppNoticesState) => void) {
  return listen<AppNoticesState>(APP_NOTICES_CHANGED_EVENT, (event) => handler(event.payload));
}
