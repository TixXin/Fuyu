import type { AgentSessionSummary } from "./api";

type SessionRef = Pick<AgentSessionSummary, "provider" | "sessionId">;
type Listed = SessionRef & Pick<AgentSessionSummary, "closed" | "remoteHost">;

export function frontQuery(targets: readonly SessionRef[], sessions: readonly Listed[]): SessionRef[] {
  const refs = new Map<string, SessionRef>();
  for (const session of [...targets, ...sessions.filter((other) => !other.closed && !other.remoteHost)]) {
    if (session.sessionId && !refs.has(session.sessionId)) refs.set(session.sessionId, { provider: session.provider, sessionId: session.sessionId });
  }
  return [...refs.values()];
}

export function clearlyInFront(inFront: readonly string[], targets: readonly SessionRef[]): string[] {
  const front = new Set(inFront);
  if (front.size !== 1) return [];
  return targets.filter((target) => front.has(target.sessionId)).map((target) => target.sessionId);
}
