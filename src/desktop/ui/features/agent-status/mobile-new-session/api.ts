import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { open } from "@tauri-apps/plugin-dialog";

export type NewSessionPermissionCap = "default" | "acceptEdits";

export type AllowedNewSessionDir = {
  id: string;
  path: string;
  label: string;
  addedAt: number;
};

export type NewSessionGrant = {
  enabled: boolean;
  allowedDevices: string[];
  dirs: AllowedNewSessionDir[];
  agents: string[];
  maxPermissionMode: NewSessionPermissionCap;
  updatedAt: number;
};

export type NewSessionLogEntry = {
  at: number;
  deviceId: string;
  pairedName: string;
  dirId: string;
  dirLabel: string;
  dirPath: string;
  provider: string;
  permissionMode: string;
  sessionId?: string;
  accepted: boolean;
  pending: boolean;
  errorCode?: string;
  retryAfterMs?: number;
  textBytes: number;
  textSha256Prefix: string;
  clientId: string;
};

export type PairedPhoneSummary = {
  id: string;
  name: string;
  pairedAt: number;
};

export type RecentDirCandidate = {
  path: string;
  label: string;
  claudeTrusted: boolean;
  forbiddenReason?: string;
};

export type InstalledAgentOption = {
  provider: string;
  installed: boolean;
};

export type MobileNewSessionState = {
  grant: NewSessionGrant;
  logs: NewSessionLogEntry[];
  pairedDevices: PairedPhoneSummary[];
  recentDirs: RecentDirCandidate[];
  installedAgents: InstalledAgentOption[];
  runningCount: number;
};

export type NewSessionDirInput = {
  id?: string | null;
  path: string;
  label?: string | null;
};

export type SetNewSessionGrantInput = {
  enabled: boolean;
  allowedDevices: string[];
  dirs: NewSessionDirInput[];
  agents: string[];
  maxPermissionMode: NewSessionPermissionCap;
};

export const MOBILE_NEW_SESSION_GRANTS_CHANGED_EVENT = "mobile-new-session-grants-changed";

export function getMobileNewSessionGrant() {
  return invoke<MobileNewSessionState>("get_mobile_new_session_grant");
}

export function setMobileNewSessionGrant(input: SetNewSessionGrantInput, stopRunning?: boolean) {
  return invoke<NewSessionGrant>("set_mobile_new_session_grant", {
    input,
    stopRunning: stopRunning ?? false,
  });
}

export function clearMobileNewSessionLog() {
  return invoke<void>("clear_mobile_new_session_log");
}

export function stopMobileNewSessions() {
  return invoke<number>("stop_mobile_new_sessions");
}

export function listenMobileNewSessionGrantsChanged(onChange: (grant: NewSessionGrant) => void) {
  return listen<NewSessionGrant>(MOBILE_NEW_SESSION_GRANTS_CHANGED_EVENT, (event) => onChange(event.payload));
}

export async function pickMobileNewSessionDir(title: string): Promise<string | null> {
  const picked = await open({ directory: true, multiple: false, title });
  return typeof picked === "string" ? picked : null;
}
