import type { AgentAlert, AgentAlertKind } from "./alerts.ts";
import type { AgentSessionSummary } from "./api";
import { sessionKey } from "./unseen.ts";

export type IslandAlert = { kind: AgentAlertKind; key: string; phase: AgentSessionSummary["phase"] };

export type PendingAlert = IslandAlert & { since: number };

export const ALERT_WAITS_MS = 10_000;

const KINDS: ReadonlySet<unknown> = new Set<AgentAlertKind>(["started", "completed", "failed", "waiting"]);

export function readIslandAlerts(payload: unknown): IslandAlert[] {
  const alerts = payload && typeof payload === "object" ? (payload as { alerts?: unknown }).alerts : null;
  if (!Array.isArray(alerts)) return [];
  return alerts.filter((alert): alert is IslandAlert => Boolean(alert) && typeof alert === "object" && KINDS.has(alert.kind) && typeof alert.key === "string" && typeof alert.phase === "string");
}

export function addPending(pending: readonly PendingAlert[], alerts: readonly IslandAlert[], now: number): PendingAlert[] {
  const keys = new Set(alerts.map((alert) => alert.key));
  return [...pending.filter((alert) => !keys.has(alert.key)), ...alerts.map((alert) => ({ ...alert, since: now }))];
}

export function matchAlerts(pending: readonly PendingAlert[], sessions: readonly AgentSessionSummary[], now: number): { ready: AgentAlert[]; pending: PendingAlert[] } {
  const current = new Map(sessions.map((session) => [sessionKey(session), session]));
  const ready: AgentAlert[] = [];
  const left = pending.filter((alert) => {
    const session = current.get(alert.key);
    if (session?.phase !== alert.phase) return now - alert.since < ALERT_WAITS_MS;
    ready.push({ kind: alert.kind, session });
    return false;
  });
  return { ready, pending: left };
}
