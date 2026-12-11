import type { TextKey } from "../../i18n/zh.ts";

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

export function pendingBySession(approvals: { sessionId: string }[]): Map<string, number> {
  const counts = new Map<string, number>();
  for (const item of approvals) counts.set(item.sessionId, (counts.get(item.sessionId) ?? 0) + 1);
  return counts;
}

export function groupSessions<T extends Groupable>(sessions: T[], pending: Map<string, number>): SessionSection<T>[] {
  const buckets = new Map<GroupId, T[]>(ORDER.map((id) => [id, []]));
  for (const session of sessions) buckets.get(groupOf(session.light, pending.get(session.sessionId) ?? 0))?.push(session);
  return ORDER.map((id) => ({ id, title: TITLES[id], data: [...(buckets.get(id) ?? [])].sort((a, b) => b.updatedAt - a.updatedAt) })).filter((section) => section.data.length > 0);
}
