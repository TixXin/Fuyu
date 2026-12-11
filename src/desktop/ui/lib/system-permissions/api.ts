import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";

export type SystemPermissionKind = "accessibility" | "screenRecording";
export type SystemPermission = { kind: SystemPermissionKind; granted: boolean };
export type KeychainKind =
  | "translationAddress"
  | "translationKey"
  | "calendar"
  | "mail"
  | "phonePush"
  | "planUsage"
  | "relayBalance"
  | "appleMusic"
  | "networkProxy"
  | "syncWebdav"
  | "syncEncryption"
  | "syncLan"
  | "sync"
  | "plugin"
  | "pluginAccount"
  | "other";
export type KeychainItem = { service: string; account: string; kind: KeychainKind; detail: string | null; label: string; needsApproval: boolean };
export type KeychainAccess = { total: number; needsApproval: number; items: KeychainItem[] };
export type KeychainLabel = { service: string; account: string; label: string };
export type KeychainProgress = { index: number; total: number; kind: KeychainKind; detail: string | null };
export const KEYCHAIN_ACCESS_PROGRESS_EVENT = "keychain-access-progress";
export type DeviceKind = "camera" | "microphone";

export function getSystemPermissions() {
  return invoke<SystemPermission[]>("get_system_permissions");
}

export function requestSystemPermission(kind: SystemPermissionKind) {
  return invoke<boolean>("request_system_permission", { kind });
}

export function openSystemPermission(kind: SystemPermissionKind) {
  return invoke<void>("open_system_permission", { kind });
}

export function getKeychainAccess() {
  return invoke<KeychainAccess | null>("get_keychain_access");
}

export function approveKeychainAccess(labels: KeychainLabel[]) {
  return invoke<KeychainAccess | null>("approve_keychain_access", { labels });
}

export function labelKeychainItems(labels: KeychainLabel[]) {
  return invoke<KeychainAccess | null>("label_keychain_items", { labels });
}

export function listenKeychainProgress(handler: (progress: KeychainProgress) => void) {
  return listen<KeychainProgress>(KEYCHAIN_ACCESS_PROGRESS_EVENT, ({ payload }) => handler(payload));
}

export function openDevicePrivacySettings(device: DeviceKind) {
  return invoke<void>("open_device_privacy_settings", { device });
}

export type PasteboardAccess = "default" | "ask" | "allow" | "deny";

export function getPasteboardAccess() {
  return invoke<PasteboardAccess | null>("get_pasteboard_access");
}

export function openPasteboardSettings() {
  return invoke<void>("open_system_permission", { kind: "pasteboard" });
}
