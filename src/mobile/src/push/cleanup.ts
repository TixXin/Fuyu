import { notificationRecord, targetFromNotificationData } from "./deepLink.ts";
import { sameViewingTarget, type ViewingTarget } from "./foregroundPolicy.ts";

export type PresentedNotice = { id: string; data: unknown };
export type PendingSnapshot = { known: Record<string, number[]>; paired: string[] };
export type CleanupPlan = { dismiss: string[]; dismissAll: boolean; badge: number | null };

export function pendingTotal(known: Record<string, number[]>): number {
  return Object.values(known).reduce((sum, ids) => sum + ids.length, 0);
}

export function planCleanup(
  presented: PresentedNotice[],
  pending: PendingSnapshot,
  dismissAllWhenEmpty: boolean,
  viewing: ViewingTarget | null = null,
): CleanupPlan {
  const dismiss: string[] = [];
  for (const notice of presented) {
    const target = targetFromNotificationData(notice.data);
    if (!target) continue;
    const waiting = pending.known[target.desktopId];
    if (target.screen === "approval") {
      if (waiting && (!target.approvalId || !waiting.includes(Number(target.approvalId)))) dismiss.push(notice.id);
    } else if (target.screen === "session" && viewing && target.provider && target.sessionId) {
      if (sameViewingTarget(viewing, { desktopId: target.desktopId, provider: target.provider, sessionId: target.sessionId })) {
        dismiss.push(notice.id);
      }
    } else if (typeof notificationRecord(notice.data)?.screen !== "string") {
      dismiss.push(notice.id);
    }
  }
  const everyoneKnown = pending.paired.length > 0 && pending.paired.every((id) => id in pending.known);
  const total = pendingTotal(pending.known);
  return { dismiss, dismissAll: dismissAllWhenEmpty && everyoneKnown && total === 0, badge: pending.paired.length === 0 ? 0 : Object.keys(pending.known).length ? total : null };
}
