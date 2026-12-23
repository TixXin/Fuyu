import { agentDisplayName, redactPushText } from "../core/client.ts";
import type { LiveNativePayload } from "../core/pushNative.ts";
import type { TextKey } from "../i18n/zh.ts";
import { sessionMuteKey, type MutedSessionRef } from "./prefs.ts";

export type LiveLevel = "basic" | "title";
export type LivePrefs = { enabled: boolean; level: LiveLevel };
export type LiveStage = "start" | "update" | "waiting" | "done";

export const DEFAULT_LIVE_PREFS: LivePrefs = { enabled: true, level: "basic" };

export type PhoneLiveSession = {
  provider: string;
  sessionId: string;
  title?: string | null;
  light: string;
  turnStartedAt?: number;
  updatedAt?: number;
  activityKind?: string;
  pendingApprovals?: number;
};

export type PhoneLiveApproval = {
  id: number;
  kind?: string;
  agent?: string;
  sessionId?: string;
};

export type PhoneLiveSnapshot = {
  state: LiveNativePayload["state"];
  agent: string;
  provider: string;
  sessionId: string;
  category: LiveNativePayload["category"];
  count: number;
  startedAt: number;
  computer: string;
  title?: string;
  screen: "approval" | "session";
  approvalId?: string;
  signature: string;
};

const VALID_CATEGORIES = new Set<LiveNativePayload["category"]>([
  "reading",
  "editing",
  "running",
  "searching",
  "thinking",
  "working",
]);

function cut(text: string, max: number): string {
  const chars = [...text.replace(/\s+/g, " ").trim()];
  return chars.length > max ? `${chars.slice(0, max - 1).join("")}…` : chars.join("");
}

export function normalizeLiveCategory(value: unknown): LiveNativePayload["category"] {
  return typeof value === "string" && VALID_CATEGORIES.has(value as LiveNativePayload["category"])
    ? (value as LiveNativePayload["category"])
    : "working";
}

function startedAtOf(session: PhoneLiveSession, now: number): number {
  if (typeof session.turnStartedAt === "number" && Number.isFinite(session.turnStartedAt) && session.turnStartedAt > 0) {
    return session.turnStartedAt;
  }
  if (typeof session.updatedAt === "number" && Number.isFinite(session.updatedAt) && session.updatedAt > 0) {
    return session.updatedAt;
  }
  return now;
}

export function selectPhoneLiveState(input: {
  desktopName: string;
  sessions: readonly PhoneLiveSession[];
  approvals?: readonly PhoneLiveApproval[];
  mutedSessions?: readonly MutedSessionRef[];
  level: LiveLevel;
  now: number;
  tracked?: Pick<PhoneLiveSession, "provider" | "sessionId"> | null;
}): PhoneLiveSnapshot | null {
  const approvals = input.approvals ?? [];
  const mutedKeys = new Set((input.mutedSessions ?? []).map((item) => sessionMuteKey(item.provider, item.sessionId)));
  const computer = cut(input.desktopName || "Fuyu", 48) || "Fuyu";
  const needs: { session: PhoneLiveSession; approval?: PhoneLiveApproval }[] = [];
  const failed: PhoneLiveSession[] = [];
  const yourTurn: PhoneLiveSession[] = [];
  const working: PhoneLiveSession[] = [];

  for (const session of input.sessions) {
    const approval = approvals.find((item) => item.agent === session.provider && item.sessionId === session.sessionId);
    const hasApproval = session.light === "needs" || (session.pendingApprovals ?? 0) > 0 || Boolean(approval);
    if (hasApproval) {
      needs.push({ session, approval });
      continue;
    }
    if (mutedKeys.has(sessionMuteKey(session.provider, session.sessionId))) continue;
    if (session.light === "failed") failed.push(session);
    else if (session.light === "yourTurn") yourTurn.push(session);
    else if (session.light === "working") working.push(session);
  }

  const trackedFailed = failed.find((item) => item.provider === input.tracked?.provider && item.sessionId === input.tracked?.sessionId);
  let picked: PhoneLiveSession | null = null;
  let state: LiveNativePayload["state"] | null = null;
  let approvalId: string | undefined;

  if (needs.length > 0) {
    const first = needs[0];
    picked = first.session;
    state = first.approval?.kind === "question" ? "question" : "waiting";
    if (first.approval) approvalId = String(first.approval.id);
  } else if (trackedFailed) {
    picked = trackedFailed;
    state = "error";
  } else if (yourTurn.length > 0) {
    picked = yourTurn[0];
    state = "yourTurn";
  } else if (working.length > 0) {
    working.sort((a, b) => startedAtOf(a, input.now) - startedAtOf(b, input.now));
    picked = working[0];
    state = "working";
  }

  if (!picked || !state) return null;

  const count = Math.max(0, needs.length + yourTurn.length + working.length - (state === "error" ? 0 : 1));
  const category = state === "working" ? normalizeLiveCategory(picked.activityKind) : "working";
  const title = input.level === "title" && picked.title ? cut(redactPushText(picked.title), 24) : undefined;
  const startedAt = startedAtOf(picked, input.now);
  const agent = cut(agentDisplayName(picked.provider), 48) || picked.provider;
  const screen: "approval" | "session" = state === "waiting" || state === "question" ? "approval" : "session";
  const signature = [state, picked.provider, picked.sessionId, category, count, title ?? "", approvalId ?? ""].join("|");

  return {
    state,
    agent,
    provider: picked.provider,
    sessionId: picked.sessionId,
    category,
    count,
    startedAt,
    computer,
    ...(title ? { title } : {}),
    screen,
    ...(approvalId ? { approvalId } : {}),
    signature,
  };
}

export function decideLiveTransition(input: {
  appActive: boolean;
  enabled: boolean;
  supported: boolean;
  currentActive: boolean;
  lastSignature: string | null;
  next: PhoneLiveSnapshot | null;
}): "noop" | "start" | "update" | "end-done" | "end-error" | "end-immediate" {
  if (!input.supported) return "noop";
  if (!input.enabled) return "end-immediate";
  if (!input.next) {
    return input.currentActive ? "end-done" : "noop";
  }
  if (input.next.state === "error") {
    return input.currentActive ? "end-error" : "noop";
  }
  if (!input.currentActive) {
    return input.appActive ? "start" : "noop";
  }
  return input.lastSignature === input.next.signature ? "noop" : "update";
}

export type LiveOrderState = { boot: string; seq: number; ts: number };

export function acceptLiveOrder(
  prev: LiveOrderState,
  next: { boot?: string; seq?: number; ts: number },
  force = false,
): { accepted: boolean; state: LiveOrderState } {
  const seq = typeof next.seq === "number" && Number.isSafeInteger(next.seq) && next.seq > 0 ? next.seq : 0;
  const boot = typeof next.boot === "string" ? next.boot : "";
  const ts = Number.isFinite(next.ts) && next.ts > 0 ? next.ts : 0;
  const ordered = seq > 0 && boot !== "";
  const prevOrdered = prev.seq > 0 && prev.boot !== "";
  if (!force) {
    if (ordered) {
      if (prevOrdered && prev.boot === boot && seq <= prev.seq) return { accepted: false, state: prev };
    } else if (prevOrdered || (prev.ts > 0 && ts > 0 && ts < prev.ts)) {
      return { accepted: false, state: prev };
    }
  }
  const prevTs = prev.ts;
  const nextTs = ts > 0 ? (force ? ts : Math.max(prevTs, ts)) : prevTs;
  if (ordered) {
    const sameBoot = prevOrdered && prev.boot === boot;
    return { accepted: true, state: { boot, seq: sameBoot && !force ? Math.max(prev.seq, seq) : seq, ts: nextTs } };
  }
  return { accepted: true, state: force ? { boot: "", seq: 0, ts: nextTs } : { ...prev, ts: nextTs } };
}

export type LivePreviewStep = {
  index: number;
  delayMs: number;
  stage: LiveStage;
  stageKey: TextKey;
  payload: LiveNativePayload;
};

export const PREVIEW_TOTAL_MS = 20_000;

export function buildPreviewSteps(input: {
  desktopId: string;
  computer: string;
  level: LiveLevel;
  demoTitle: string;
  now: number;
}): LivePreviewStep[] {
  const startedAt = input.now;
  const title = input.level === "title" ? cut(input.demoTitle, 24) : undefined;
  const base = {
    desktopId: input.desktopId,
    agent: "Claude Code",
    computer: cut(input.computer || "Fuyu", 48) || "Fuyu",
    startedAt,
    ...(title ? { title } : {}),
    provider: "claudeCode",
    sessionId: "demo-preview",
    usePushToken: false,
  };
  return [
    {
      index: 1,
      delayMs: 0,
      stage: "start",
      stageKey: "liveStageStart",
      payload: { ...base, ts: input.now, state: "working", category: "reading", count: 0, screen: "session" },
    },
    {
      index: 2,
      delayMs: 5_000,
      stage: "update",
      stageKey: "liveStageUpdate",
      payload: { ...base, ts: input.now + 5_000, state: "working", category: "running", count: 1, screen: "session" },
    },
    {
      index: 3,
      delayMs: 10_000,
      stage: "waiting",
      stageKey: "liveStageWaiting",
      payload: { ...base, ts: input.now + 10_000, state: "waiting", category: "working", count: 1, screen: "approval", approvalId: "preview" },
    },
    {
      index: 4,
      delayMs: 16_000,
      stage: "done",
      stageKey: "liveStageDone",
      payload: { ...base, ts: input.now + 16_000, state: "done", category: "working", count: 0, screen: "session", dismissAfterSeconds: 4 },
    },
  ];
}

export function liveCategoryTextKey(category: LiveNativePayload["category"]): TextKey {
  switch (category) {
    case "reading": return "liveCatReading";
    case "editing": return "liveCatEditing";
    case "running": return "liveCatRunning";
    case "searching": return "liveCatSearching";
    case "thinking": return "liveCatThinking";
    default: return "liveCatWorking";
  }
}

export function liveStatusTextKey(state: LiveNativePayload["state"]): TextKey {
  switch (state) {
    case "waiting": return "liveStatusWaiting";
    case "question": return "liveStatusQuestion";
    case "yourTurn": return "liveStatusYourTurn";
    case "done": return "liveStatusDone";
    case "error": return "liveStatusError";
    default: return "liveStatusWorking";
  }
}
