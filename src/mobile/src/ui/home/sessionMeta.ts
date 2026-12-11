import type { AgentSessionEntry } from "../../core/client.ts";

const MINUTE_MS = 60_000;

export function runningMinutes(session: Pick<AgentSessionEntry, "light" | "turnStartedAt">, now: number): number | null {
  if (session.light !== "working" || typeof session.turnStartedAt !== "number") return null;
  const elapsed = now - session.turnStartedAt;
  if (!Number.isFinite(elapsed) || elapsed < 0) return null;
  return Math.max(1, Math.floor(elapsed / MINUTE_MS));
}

export function replyLine(session: Pick<AgentSessionEntry, "lastReply">): string | null {
  const line = typeof session.lastReply === "string" ? session.lastReply.replace(/\s+/g, " ").trim() : "";
  return line ? line : null;
}

export function pendingCount(session: Pick<AgentSessionEntry, "pendingApprovals">): number {
  const count = session.pendingApprovals;
  return typeof count === "number" && Number.isInteger(count) && count > 0 ? count : 0;
}

export function pendingFromSessions(sessions: readonly (Pick<AgentSessionEntry, "pendingApprovals"> & { sessionId: string })[]): Map<string, number> {
  const counts = new Map<string, number>();
  for (const session of sessions) {
    const count = pendingCount(session);
    if (count > 0) counts.set(session.sessionId, (counts.get(session.sessionId) ?? 0) + count);
  }
  return counts;
}
