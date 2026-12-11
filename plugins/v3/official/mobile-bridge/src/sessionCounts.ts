type SessionLike = { provider?: unknown; sessionId?: unknown; pendingApprovals?: number };
type ApprovalLike = { agent?: unknown; sessionId?: unknown };

const keyOf = (provider: unknown, sessionId: unknown) => `${String(provider ?? "")}\u0000${String(sessionId ?? "")}`;

export function withPendingApprovals<T extends { sessions?: unknown }>(answer: T, approvals: readonly ApprovalLike[]): T {
  if (!answer || !Array.isArray(answer.sessions)) return answer;
  const counts = new Map<string, number>();
  for (const approval of approvals) {
    if (typeof approval?.sessionId !== "string" || !approval.sessionId) continue;
    const key = keyOf(approval.agent, approval.sessionId);
    counts.set(key, (counts.get(key) ?? 0) + 1);
  }
  const sessions = (answer.sessions as SessionLike[]).map((session) => {
    const count = counts.get(keyOf(session?.provider, session?.sessionId)) ?? 0;
    return count > 0 ? { ...session, pendingApprovals: count } : session;
  });
  return { ...answer, sessions };
}
