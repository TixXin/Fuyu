import type { SystemPermission, SystemPermissionKind } from "./api";

export type PermissionRowPhase = "granted" | "missing" | "restartNeeded" | "stale";

export function permissionRowPhase(
  permission: SystemPermission,
  asked: ReadonlySet<SystemPermissionKind>,
  recheck: ReadonlySet<SystemPermissionKind>,
): PermissionRowPhase {
  if (permission.granted) return "granted";
  if (permission.kind === "screenRecording") {
    if (asked.has(permission.kind)) return "restartNeeded";
    if (recheck.has(permission.kind)) return "stale";
    return "missing";
  }
  return asked.has(permission.kind) ? "stale" : "missing";
}
