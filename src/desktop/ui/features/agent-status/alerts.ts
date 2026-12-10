import type { AgentSessionSummary, ReplyMarker } from "./api";
import type { IslandSettings } from "../../lib/settings/types";
import { sessionKey } from "./unseen.ts";
import { rememberedPhase, replyEnding } from "./sessionLight.ts";
import type { AgentAlertStarted } from "./agentSettings";

export type AgentAlertKind = "started" | "completed" | "failed" | "waiting";

export type AgentAlert = { kind: AgentAlertKind; session: AgentSessionSummary };

export type AgentAlertKinds = Record<Exclude<AgentAlertKind, "started">, boolean> & {
  started: AgentAlertStarted;
  approval?: boolean;
  question?: boolean;
};

export type WaitingCategory = "approval" | "question";

const QUESTION_TOOL = "AskUserQuestion";

type Phase = AgentSessionSummary["phase"];

type Turn = { startedAt: number | null; endedAt: number; reply: string | null };

export type SessionPhases = { phases: ReadonlyMap<string, Phase>; worked: ReadonlySet<string>; turns: ReadonlyMap<string, Turn> };

export const RECENT_COMPLETION_MS = 15_000;

const isWorking = (phase: Phase) => phase === "running" || phase === "waiting" || phase === "stale";

const turnOf = (session: AgentSessionSummary): Turn => ({ startedAt: session.turnStartedAt, endedAt: session.updatedAt, reply: session.lastMessage });

export function endedBetweenLooks(before: Turn | undefined, session: AgentSessionSummary, now: number) {
  if (session.phase !== "completed" || !Number.isFinite(session.updatedAt)) return false;
  if (!before) {
    if (session.turnStartedAt == null && session.lastMessage == null && session.replyMarker == null) return false;
    return Math.abs(now - session.updatedAt) <= RECENT_COMPLETION_MS;
  }
  if (session.turnStartedAt != null && before.startedAt != null) return session.turnStartedAt > before.startedAt;
  return session.updatedAt > before.endedAt && session.lastMessage !== before.reply;
}

export function phasesOf(sessions: AgentSessionSummary[], previous: SessionPhases | null = null, now = Date.now()): SessionPhases {
  const worked = new Set(previous?.worked);
  const turns = new Map(previous?.turns);
  for (const session of sessions) {
    const key = sessionKey(session);
    if (!previous || isWorking(session.phase) || endedBetweenLooks(previous.turns.get(key), session, now)) worked.add(key);
    turns.set(key, turnOf(session));
  }
  return { phases: new Map(sessions.map((session) => [sessionKey(session), rememberedPhase(session)])), worked, turns };
}

export function waitingCategory(
  session: Pick<AgentSessionSummary, "phase" | "currentTool" | "replyMarker" | "replyAsks" | "backgroundTasks">,
): WaitingCategory {
  if (session.currentTool?.name === QUESTION_TOOL) return "question";
  if (session.phase === "completed" && replyEnding(session) === "yourTurn") return "question";
  return "approval";
}

export function waitingAllowed(
  session: Pick<AgentSessionSummary, "phase" | "currentTool" | "replyMarker" | "replyAsks" | "backgroundTasks">,
  kinds: Pick<AgentAlertKinds, "waiting" | "approval" | "question">,
): boolean {
  const allowed = waitingCategory(session) === "question" ? kinds.question : kinds.approval;
  return allowed ?? kinds.waiting;
}

export function alertKindsOf(
  settings: Pick<IslandSettings, "agentAlertStarted" | "agentAlertCompleted" | "agentAlertFailed" | "agentAlertWaiting"> &
    Partial<Pick<IslandSettings, "agentAlertApproval" | "agentAlertQuestion">>,
): AgentAlertKinds {
  const approval = settings.agentAlertApproval ?? settings.agentAlertWaiting;
  const question = settings.agentAlertQuestion ?? settings.agentAlertWaiting;
  return {
    started: settings.agentAlertStarted,
    completed: settings.agentAlertCompleted,
    failed: settings.agentAlertFailed,
    waiting: approval || question,
    approval,
    question,
  };
}

export function alertKind(before: Phase | undefined, after: Phase, marker: ReplyMarker | null = null): AgentAlertKind | null {
  if (after === "waiting" && before !== "waiting") return "waiting";
  if (after === "running" && (before === undefined || before === "completed" || before === "failed")) return "started";
  if (before === undefined) return null;
  if (after === "failed" && before !== "failed") return "failed";
  if (after === "completed" && (before === "running" || before === "waiting" || before === "stale")) {
    return marker === "yourTurn" ? "waiting" : marker === "background" ? null : "completed";
  }
  return null;
}

export function detectAlerts(
  previous: SessionPhases | null,
  sessions: AgentSessionSummary[],
  kinds: AgentAlertKinds,
  now = Date.now(),
): AgentAlert[] {
  return sessions.flatMap((session) => {
    const key = sessionKey(session);
    const ended = endedBetweenLooks(previous?.turns.get(key), session, now);
    if (!previous && !ended) return [];
    const kind = alertKind(ended ? "running" : previous?.phases.get(key), session.phase, replyEnding(session));
    if (!kind) return [];
    const on = kind === "started"
      ? kinds.started === "everyTurn" || (kinds.started === "newSession" && !previous?.worked.has(key))
      : kind === "waiting"
        ? waitingAllowed(session, kinds)
        : kinds[kind];
    return on ? [{ kind, session }] : [];
  });
}

export function isWaitingOnUser(session: AgentSessionSummary) {
  return session.phase === "waiting" || (session.phase === "completed" && session.replyMarker === "yourTurn");
}

export type WaitingReminders = { since: Map<string, number>; reminded: Set<string> };

export function trackWaiting(state: WaitingReminders, sessions: AgentSessionSummary[], now: number) {
  const waiting = new Set<string>();
  for (const session of sessions) {
    if (!isWaitingOnUser(session)) continue;
    const key = sessionKey(session);
    waiting.add(key);
    if (!state.since.has(key)) state.since.set(key, now);
  }
  for (const key of [...state.since.keys()]) {
    if (!waiting.has(key)) {
      state.since.delete(key);
      state.reminded.delete(key);
    }
  }
}

export function takeDueReminders(state: WaitingReminders, sessions: AgentSessionSummary[], now: number, delayMs: number, looked: (session: AgentSessionSummary) => boolean = () => false) {
  trackWaiting(state, sessions, now);
  const due: AgentSessionSummary[] = [];
  for (const session of sessions) {
    const key = sessionKey(session);
    const since = state.since.get(key);
    if (since !== undefined && now - since >= delayMs && !state.reminded.has(key) && !looked(session)) {
      state.reminded.add(key);
      due.push(session);
    }
  }
  return due;
}
