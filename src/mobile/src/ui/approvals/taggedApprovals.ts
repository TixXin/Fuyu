import type { Approval } from "./ApprovalCard.tsx";

export type TaggedApproval = Approval & { desktopId: string; key: string };

export function approvalKey(desktopId: string, id: number): string {
  return `${desktopId}\u0000${id}`;
}

export function tagApprovals(byDesktop: Record<string, { approvals?: Approval[] } | undefined>, online: ReadonlySet<string>): TaggedApproval[] {
  const out: TaggedApproval[] = [];
  for (const [desktopId, answer] of Object.entries(byDesktop)) {
    if (!online.has(desktopId)) continue;
    for (const item of answer?.approvals ?? []) out.push({ ...item, desktopId, key: approvalKey(desktopId, item.id) });
  }
  return out.sort((a, b) => a.receivedAt - b.receivedAt);
}
