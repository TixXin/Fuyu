import { invoke } from "@tauri-apps/api/core";

export type SystemPermissionKind = "accessibility" | "screenRecording";
export type SystemPermission = { kind: SystemPermissionKind; granted: boolean };
export type KeychainAccess = { total: number; needsApproval: number };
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

export function approveKeychainAccess() {
  return invoke<KeychainAccess | null>("approve_keychain_access");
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
