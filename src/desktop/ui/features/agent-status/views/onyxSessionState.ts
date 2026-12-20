import type { AgentSessionSummary } from "../api";
import { isActivePhase } from "../sessionList.ts";
import type { SessionLight } from "../sessionLight.ts";

export type OnyxCardState = "thinking" | "working" | "waiting" | "completed" | "failed";

export const ONYX_STATE_ORDER: readonly OnyxCardState[] = ["thinking", "working", "waiting", "completed", "failed"];

export function onyxCardState(session: Pick<AgentSessionSummary, "phase" | "currentTool">, light: SessionLight): OnyxCardState {
  if (light === "failed" || session.phase === "failed") return "failed";
  if (light === "needs" || light === "yourTurn" || light === "stale" || session.phase === "waiting") return "waiting";
  if (light === "working" || session.phase === "running") {
    return session.currentTool ? "working" : "thinking";
  }
  return "completed";
}

export function onyxCardProgress(session: Pick<AgentSessionSummary, "todos">): { percent: number; known: boolean } {
  if (session.todos && session.todos.total > 0) {
    const ratio = (session.todos.done / session.todos.total) * 100;
    return { percent: Math.max(8, Math.min(100, Math.round(ratio))), known: true };
  }
  return { percent: 35, known: false };
}

export function onyxCardTokens(tokens: number | null | undefined): string | null {
  if (tokens == null || !Number.isFinite(tokens) || tokens <= 0) return null;
  if (tokens < 1000) return String(Math.round(tokens));
  if (tokens < 100_000) return `${(tokens / 1000).toFixed(1).replace(/\.0$/, "")}K`;
  if (tokens < 1_000_000) return `${Math.round(tokens / 1000)}K`;
  return `${(tokens / 1_000_000).toFixed(1).replace(/\.0$/, "")}M`;
}

export function onyxCompactDuration(
  session: Pick<AgentSessionSummary, "phase" | "turnStartedAt">,
  now: number,
  fallbackAge: string,
): string {
  if (isActivePhase(session.phase) && session.turnStartedAt !== null) {
    const elapsed = Math.max(0, now - session.turnStartedAt);
    const minutes = Math.floor(elapsed / 60_000);
    if (minutes < 1) return "<1m";
    if (minutes < 60) return `${minutes}m`;
    const hours = Math.floor(minutes / 60);
    const rem = minutes % 60;
    return rem > 0 ? `${hours}h ${rem}m` : `${hours}h`;
  }
  return fallbackAge;
}

export function onyxFooterCounts(
  items: readonly { session: Pick<AgentSessionSummary, "phase" | "currentTool">; light: SessionLight }[],
): Array<{ state: OnyxCardState; count: number }> {
  const counts: Record<OnyxCardState, number> = {
    thinking: 0,
    working: 0,
    waiting: 0,
    completed: 0,
    failed: 0,
  };
  for (const item of items) {
    counts[onyxCardState(item.session, item.light)] += 1;
  }
  return ONYX_STATE_ORDER.filter((state) => counts[state] > 0).map((state) => ({ state, count: counts[state] }));
}

export function onyxCardActionText(
  session: Pick<AgentSessionSummary, "currentTool" | "lastMessage" | "lastPrompt" | "todos">,
  showActivity: boolean,
  yourPrompt: (prompt: string) => string,
): string | null {
  if (showActivity && session.currentTool) {
    return session.currentTool.detail
      ? `${session.currentTool.name} ${session.currentTool.detail}`
      : session.currentTool.name;
  }
  if (session.lastMessage) return session.lastMessage;
  if (showActivity && session.lastPrompt) return yourPrompt(session.lastPrompt);
  if (session.todos?.current) return session.todos.current;
  return null;
}

export function onyxDetailProgressText(
  session: Pick<AgentSessionSummary, "lastMessage" | "lastPrompt" | "todos">,
  fallback: string,
): string {
  return session.lastMessage || session.todos?.current || session.lastPrompt || fallback;
}
