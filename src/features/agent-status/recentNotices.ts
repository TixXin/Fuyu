import type { AgentAlertKind } from "./alerts.ts";
import type { AgentSessionSummary } from "./api";
import { isTestSession } from "./testNotice.ts";
import { sessionKey } from "./unseen.ts";

export type RecentNotice = {
  key: string;
  kind: AgentAlertKind;
  session: AgentSessionSummary;
  dismissedAt: number;
};

type DismissedLike = {
  key: string;
  kind: AgentAlertKind;
  session: AgentSessionSummary;
  recalled?: boolean;
};

export function recordRecentNotices(
  recent: readonly RecentNotice[],
  dismissed: readonly DismissedLike[],
  limit: number,
  now: number,
): RecentNotice[] {
  if (limit <= 0 || dismissed.length === 0) return limit <= 0 ? [] : [...recent];
  const fresh = dismissed.filter((entry) => !entry.recalled && !isTestSession(entry.session));
  if (fresh.length === 0) return recent.slice(0, limit);
  const incoming = fresh.map((entry, index): RecentNotice => ({
    key: entry.key,
    kind: entry.kind,
    session: entry.session,
    dismissedAt: now + index,
  }));
  const incomingKeys = new Set(incoming.map((entry) => entry.key));
  return [...incoming, ...recent.filter((entry) => !incomingKeys.has(entry.key))].slice(0, limit);
}

export function trimRecentNotices(recent: readonly RecentNotice[], limit: number): RecentNotice[] {
  if (limit <= 0) return [];
  return recent.length > limit ? recent.slice(0, limit) : [...recent];
}

export function removeRecentNotice(recent: readonly RecentNotice[], key: string): RecentNotice[] {
  return recent.filter((entry) => entry.key !== key);
}

export function syncRecentNotices(recent: readonly RecentNotice[], sessions: readonly AgentSessionSummary[]): RecentNotice[] {
  if (recent.length === 0) return [];
  const live = new Map(sessions.map((session) => [sessionKey(session), session]));
  let changed = false;
  const next = recent.map((entry) => {
    const current = live.get(entry.key);
    if (!current || current === entry.session) return entry;
    const merged: AgentSessionSummary = current.lastMessage ? current : { ...current, lastMessage: entry.session.lastMessage };
    changed = true;
    return { ...entry, session: merged };
  });
  return changed ? next : [...recent];
}
