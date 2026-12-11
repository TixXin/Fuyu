import { invoke } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";

export type MobileSurfaceLevel = "read" | "write" | "control";

export type MobileSurfaceGrant = {
  pluginId: string;
  read: boolean;
  write: boolean;
  control: boolean;
  builtin: boolean;
  updatedAt: number;
};

export type MobileSurfaceAuditOutcome = "succeeded" | "denied" | "rateLimited" | "failed";

export type MobileSurfaceAuditEntry = {
  at: number;
  device: string;
  pluginId: string;
  level: MobileSurfaceLevel;
  method: string;
  outcome: MobileSurfaceAuditOutcome;
};

export const MOBILE_SURFACE_GRANTS_CHANGED_EVENT = "mobile-surface-grants-changed";

export function getMobileSurfaceGrants(): Promise<MobileSurfaceGrant[]> {
  return invoke<MobileSurfaceGrant[]>("get_mobile_surface_grants");
}

export function setMobileSurfaceGrant(pluginId: string, level: MobileSurfaceLevel, granted: boolean): Promise<MobileSurfaceGrant> {
  return invoke<MobileSurfaceGrant>("set_mobile_surface_grant", { pluginId, level, granted });
}

export function revokeMobileSurfaceGrants(pluginId: string): Promise<boolean> {
  return invoke<boolean>("revoke_mobile_surface_grants", { pluginId });
}

export function getMobileSurfaceAudit(): Promise<MobileSurfaceAuditEntry[]> {
  return invoke<MobileSurfaceAuditEntry[]>("get_mobile_surface_audit");
}

export function listenMobileSurfaceGrantsChanged(handler: (grants: MobileSurfaceGrant[]) => void): Promise<UnlistenFn> {
  return listen<MobileSurfaceGrant[]>(MOBILE_SURFACE_GRANTS_CHANGED_EVENT, ({ payload }) => {
    handler(Array.isArray(payload) ? payload : []);
  });
}
