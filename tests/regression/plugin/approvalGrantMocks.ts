export const approvalGrants = new Map<string, { pluginId: string; level: string; grantedAt: number }>();
export const approvalRevoke = { fails: false };

export function setApprovalGrant(payload: unknown) {
  const { pluginId, level } = payload as { pluginId: string; level: string | null };
  if (level) {
    const next = { pluginId, level, grantedAt: 1000 };
    approvalGrants.set(pluginId, next);
    return next;
  }
  approvalGrants.delete(pluginId);
  if (approvalRevoke.fails) throw new Error("disk full");
  return null;
}
