import type { ApprovalsBridgeClient } from "./approvalScope.ts";

const GRANTS_THAT_APPROVE = new Set(["allow-and-deny", "allow-session-and-deny"]);

export async function phoneCanAcceptEdits(approvals: Pick<ApprovalsBridgeClient, "permission"> | undefined): Promise<boolean> {
  if (typeof approvals?.permission !== "function") return false;
  const status = await approvals.permission().catch(() => null);
  return typeof status?.decideGrant === "string" && GRANTS_THAT_APPROVE.has(status.decideGrant);
}

export function withoutAcceptEdits<T>(caps: T): T {
  const value = caps as { permissionModes?: unknown } | null;
  if (!value || !Array.isArray(value.permissionModes) || !value.permissionModes.includes("acceptEdits")) return caps;
  return { ...caps, permissionModes: value.permissionModes.filter((mode) => mode !== "acceptEdits") };
}

export async function assertPermissionModeAllowed(mode: string | undefined, approvals: Pick<ApprovalsBridgeClient, "permission"> | undefined): Promise<void> {
  if (mode !== "acceptEdits") return;
  if (await phoneCanAcceptEdits(approvals)) return;
  throw Object.assign(new Error("Phone remote is not authorized to approve edits on this computer, so it cannot start a turn that edits files without asking."), { code: "PERMISSION_DENIED" });
}
