import type { TextKey } from "../../i18n/zh.ts";
import { readQuestions } from "../approvals/questionModel.ts";

export type GroupId = "needs" | "running" | "other";
type Groupable = { sessionId: string; light: string; updatedAt: number };
export type SessionSection<T> = { id: GroupId; title: TextKey; data: T[] };

const TITLES: Record<GroupId, TextKey> = { needs: "sessionsGroupNeeds", running: "sessionsGroupRunning", other: "sessionsGroupOther" };
const ORDER: GroupId[] = ["needs", "running", "other"];

export function groupOf(light: string, pending: number): GroupId {
  if (pending > 0 || light === "needs" || light === "yourTurn") return "needs";
  if (light === "working") return "running";
  return "other";
}

export function pendingBySession(approvals: readonly { sessionId: string }[]): Map<string, number> {
  const counts = new Map<string, number>();
  for (const item of approvals) counts.set(item.sessionId, (counts.get(item.sessionId) ?? 0) + 1);
  return counts;
}

export function groupSessions<T extends Groupable>(sessions: T[], pending: Map<string, number>): SessionSection<T>[] {
  const buckets = new Map<GroupId, T[]>(ORDER.map((id) => [id, []]));
  for (const session of sessions) buckets.get(groupOf(session.light, pending.get(session.sessionId) ?? 0))?.push(session);
  return ORDER.map((id) => ({ id, title: TITLES[id], data: [...(buckets.get(id) ?? [])].sort((a, b) => b.updatedAt - a.updatedAt) })).filter((section) => section.data.length > 0);
}

type Decidable = { sessionId: string; kind: string; canDecide: boolean; receivedAt: number; questions?: unknown };

export function inlineApprovals<T extends Decidable>(approvals: readonly T[]): Map<string, { item: T; more: number }> {
  const out = new Map<string, { item: T; more: number }>();
  const totals = pendingBySession(approvals);
  for (const item of approvals) {
    if (!item.canDecide) continue;
    const ok = item.kind === "permission" || (item.kind === "question" && readQuestions(item.questions) !== null);
    if (!ok) continue;
    const current = out.get(item.sessionId);
    if (!current || item.receivedAt < current.item.receivedAt) out.set(item.sessionId, { item, more: (totals.get(item.sessionId) ?? 1) - 1 });
  }
  return out;
}
