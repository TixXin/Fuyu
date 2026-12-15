import { cleanAssistantMessageText } from "../session/messageClean.ts";
import type { AgentSessionEntry } from "../../core/client.ts";
import type { TextKey } from "../../i18n/zh.ts";

const MINUTE_MS = 60_000;

export type SessionAttentionMode = "none" | "permission" | "question" | "mixed";

export type SessionAttention = {
  total: number;
  permissions: number;
  questions: number;
  mode: SessionAttentionMode;
};

export const NO_ATTENTION: SessionAttention = { total: 0, permissions: 0, questions: 0, mode: "none" };

export function runningMinutes(session: Pick<AgentSessionEntry, "light" | "turnStartedAt">, now: number): number | null {
  if (session.light !== "working" || typeof session.turnStartedAt !== "number") return null;
  const elapsed = now - session.turnStartedAt;
  if (!Number.isFinite(elapsed) || elapsed < 0) return null;
  return Math.max(1, Math.floor(elapsed / MINUTE_MS));
}

export function replyLine(session: Pick<AgentSessionEntry, "lastReply">): string | null {
  if (typeof session.lastReply !== "string") return null;
  const line = cleanAssistantMessageText(session.lastReply).replace(/\s+/g, " ").trim();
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

function makeAttention(permissions: number, questions: number): SessionAttention {
  const total = permissions + questions;
  if (total <= 0) return NO_ATTENTION;
  const mode: SessionAttentionMode = permissions > 0 && questions > 0 ? "mixed" : questions > 0 ? "question" : "permission";
  return { total, permissions, questions, mode };
}

export function attentionBySession(approvals: readonly { sessionId: string; kind?: string }[]): Map<string, SessionAttention> {
  const counts = new Map<string, { permissions: number; questions: number }>();
  for (const item of approvals) {
    const current = counts.get(item.sessionId) ?? { permissions: 0, questions: 0 };
    if (item.kind === "question") current.questions += 1;
    else current.permissions += 1;
    counts.set(item.sessionId, current);
  }
  const result = new Map<string, SessionAttention>();
  for (const [sessionId, entry] of counts) result.set(sessionId, makeAttention(entry.permissions, entry.questions));
  return result;
}

export function resolveSessionAttention(
  sessionId: string,
  approvalsKnown: boolean,
  bySession: ReadonlyMap<string, SessionAttention>,
  fallbackCount: number,
): SessionAttention {
  if (approvalsKnown) return bySession.get(sessionId) ?? NO_ATTENTION;
  return fallbackCount > 0 ? makeAttention(fallbackCount, 0) : NO_ATTENTION;
}

export type SessionRowStateKey = TextKey;

export type SessionRowStateLabel =
  | { kind: "none" }
  | { kind: "key"; key: SessionRowStateKey }
  | { kind: "beforeOffline"; stateKey: SessionRowStateKey }
  | { kind: "runningFor"; minutes: number };

export type SessionRowBadge =
  | { kind: "none" }
  | { kind: "questions"; count: number }
  | { kind: "mixed"; count: number }
  | { kind: "permissions"; count: number };

export function resolveSessionRowLabel(input: {
  online: boolean;
  beforeOffline: boolean;
  light: string;
  lightStateKey: SessionRowStateKey | null;
  wasBusyBeforeOffline: boolean;
  attention: SessionAttention;
  minutes: number | null;
}): { state: SessionRowStateLabel; badge: SessionRowBadge } {
  const { online, beforeOffline, light, lightStateKey, wasBusyBeforeOffline: wasBusy, attention, minutes } = input;
  if (!online) {
    const needsOfflineAction = light === "needs" || attention.total > 0;
    const badge: SessionRowBadge = attention.total > 0 ? { kind: "mixed", count: attention.total } : { kind: "none" };
    if (needsOfflineAction) {
      return {
        state: beforeOffline ? { kind: "beforeOffline", stateKey: "sessionsNeedsAction" } : { kind: "key", key: "sessionsNeedsAction" },
        badge,
      };
    }
    if (beforeOffline && lightStateKey && wasBusy) {
      return { state: { kind: "beforeOffline", stateKey: lightStateKey }, badge };
    }
    return { state: lightStateKey ? { kind: "key", key: lightStateKey } : { kind: "none" }, badge };
  }

  const badge: SessionRowBadge =
    attention.mode === "question"
      ? { kind: "questions", count: attention.questions }
      : attention.mode === "mixed"
        ? { kind: "mixed", count: attention.total }
        : attention.mode === "permission"
          ? { kind: "permissions", count: attention.permissions }
          : { kind: "none" };

  if (attention.mode === "question") return { state: { kind: "key", key: "sessionsNeedsAnswer" }, badge };
  if (attention.mode === "mixed") return { state: { kind: "key", key: "sessionsNeedsAction" }, badge };
  if (attention.mode === "permission") return { state: { kind: "key", key: "stateNeeds" }, badge };
  if (minutes !== null) return { state: { kind: "runningFor", minutes }, badge };
  return { state: lightStateKey ? { kind: "key", key: lightStateKey } : { kind: "none" }, badge };
}
