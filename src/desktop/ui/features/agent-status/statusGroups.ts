import type { AgentSessionSummary } from "./api";
import { sessionLight } from "./sessionLight.ts";
import { sessionKey } from "./unseen.ts";

export type StatusGroup = "need" | "run" | "review" | "done";

export const STATUS_GROUPS: readonly StatusGroup[] = ["need", "run", "review", "done"];

type GroupFields = Pick<AgentSessionSummary, "phase" | "replyMarker" | "replyAsks" | "backgroundTasks">;

export function statusGroupOf(session: GroupFields, unseen: boolean): StatusGroup {
  switch (sessionLight(session)) {
    case "needs":
    case "yourTurn":
    case "failed":
      return "need";
    case "working":
    case "stale":
      return "run";
    default:
      return unseen ? "review" : "done";
  }
}

export function statusRank(session: GroupFields, unseen: boolean): number {
  return STATUS_GROUPS.indexOf(statusGroupOf(session, unseen));
}

export function nextWaitingSession(sessions: readonly AgentSessionSummary[], lastKey: string | null): AgentSessionSummary | null {
  const waiting = sessions
    .filter((session) => !session.closed && statusGroupOf(session, false) === "need")
    .sort((a, b) => a.updatedAt - b.updatedAt || sessionKey(a).localeCompare(sessionKey(b)));
  if (waiting.length === 0) return null;
  const at = lastKey === null ? -1 : waiting.findIndex((session) => sessionKey(session) === lastKey);
  return waiting[(at + 1) % waiting.length];
}
