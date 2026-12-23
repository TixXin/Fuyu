import type {
  LiveActivityCategory,
  LiveActivityLevel,
  LiveActivityState,
  LivePushPayload,
  PushRegistration,
} from "../../../../../packages/mobile-client/src/index.mjs";
import { LIVE_CATEGORIES } from "../../../../../packages/mobile-client/src/index.mjs";
import { isSessionMuted } from "./pushPrefs.ts";
import { redactPushText } from "./pushRedact.ts";
import { agentName } from "./pushText.ts";

const TITLE_LIMIT = 24;
const COMPUTER_LIMIT = 48;

export interface LiveSessionInput {
  key: string;
  provider: string;
  sessionId: string;
  title: string | null;
  light: string;
  turnStartedAt?: number;
  updatedAt?: number;
  activityKind?: string;
  pendingApprovals?: number;
}

export interface LiveApprovalInput {
  id: number;
  kind?: string;
  agent?: string;
  sessionId?: string;
}

export interface LiveSnapshot {
  state: LiveActivityState;
  agent: string;
  provider: string;
  sessionId: string;
  category: LiveActivityCategory;
  count: number;
  startedAt: number;
  computer: string;
  title?: string;
  approvalId?: string;
  signature: string;
}

function cut(text: string, max: number): string {
  const chars = [...text.replace(/\s+/g, " ").trim()];
  return chars.length > max ? `${chars.slice(0, max - 1).join("")}…` : chars.join("");
}

export function normalizeCategory(value: unknown): LiveActivityCategory {
  return typeof value === "string" && (LIVE_CATEGORIES as readonly string[]).includes(value)
    ? (value as LiveActivityCategory)
    : "working";
}

function isMuted(push: PushRegistration | null | undefined, session: LiveSessionInput): boolean {
  return isSessionMuted(push, { provider: session.provider, sessionId: session.sessionId });
}

function findApprovalFor(
  approvals: readonly LiveApprovalInput[],
  session: LiveSessionInput,
): LiveApprovalInput | undefined {
  return approvals.find((item) => item.agent === session.provider && item.sessionId === session.sessionId);
}

function startedAtOf(session: LiveSessionInput, now: number): number {
  if (typeof session.turnStartedAt === "number" && Number.isFinite(session.turnStartedAt) && session.turnStartedAt > 0) {
    return session.turnStartedAt;
  }
  if (typeof session.updatedAt === "number" && Number.isFinite(session.updatedAt) && session.updatedAt > 0) {
    return session.updatedAt;
  }
  return now;
}

export function selectLiveSnapshot(input: {
  sessions: readonly LiveSessionInput[];
  approvals?: readonly LiveApprovalInput[];
  push?: PushRegistration | null;
  desktopName: string;
  level: LiveActivityLevel;
  now: number;
  tracked?: Pick<LiveSessionInput, "provider" | "sessionId"> | null;
}): LiveSnapshot | null {
  const approvals = input.approvals ?? [];
  const computer = cut(input.desktopName || "Fuyu", COMPUTER_LIMIT) || "Fuyu";
  const needs: { session: LiveSessionInput; approval?: LiveApprovalInput }[] = [];
  const failed: LiveSessionInput[] = [];
  const yourTurn: LiveSessionInput[] = [];
  const working: LiveSessionInput[] = [];

  for (const session of input.sessions) {
    const approval = findApprovalFor(approvals, session);
    const hasApproval = session.light === "needs" || (session.pendingApprovals ?? 0) > 0 || Boolean(approval);
    if (hasApproval) {
      needs.push({ session, approval });
      continue;
    }
    if (isMuted(input.push, session)) continue;
    if (session.light === "failed") failed.push(session);
    else if (session.light === "yourTurn") yourTurn.push(session);
    else if (session.light === "working") working.push(session);
  }

  const trackedFailed = failed.find((item) => item.provider === input.tracked?.provider && item.sessionId === input.tracked?.sessionId);
  let picked: LiveSessionInput | null = null;
  let state: LiveActivityState | null = null;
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

  const activeOthers = Math.max(0, needs.length + yourTurn.length + working.length - (state === "error" ? 0 : 1));
  const category = state === "working" ? normalizeCategory(picked.activityKind) : "working";
  const safeTitle = input.level === "title" && picked.title ? cut(redactPushText(picked.title), TITLE_LIMIT) : undefined;
  const startedAt = startedAtOf(picked, input.now);
  const agent = cut(agentName(picked.provider), 48) || picked.provider;
  const signature = [state, picked.provider, picked.sessionId, category, activeOthers, safeTitle ?? "", approvalId ?? ""].join("|");

  return {
    state,
    agent,
    provider: picked.provider,
    sessionId: picked.sessionId,
    category,
    count: activeOthers,
    startedAt,
    computer,
    ...(safeTitle ? { title: safeTitle } : {}),
    ...(approvalId ? { approvalId } : {}),
    signature,
  };
}

export function buildLivePayload(snapshot: LiveSnapshot, now: number, options?: { id?: string; seq?: number; boot?: string } | string): LivePushPayload {
  const id = typeof options === "string" ? options : options?.id;
  const seq = typeof options === "object" ? options?.seq : undefined;
  const boot = typeof options === "object" ? options?.boot : undefined;
  const open = snapshot.approvalId
    ? { screen: "approval", provider: snapshot.provider, sessionId: snapshot.sessionId, approvalId: snapshot.approvalId }
    : { screen: "session", provider: snapshot.provider, sessionId: snapshot.sessionId };
  return {
    ...(id ? { id, kind: "live" as const } : {}),
    ...(seq !== undefined ? { seq } : {}),
    ...(boot ? { boot } : {}),
    ts: now,
    state: snapshot.state,
    agent: snapshot.agent,
    category: snapshot.category,
    count: snapshot.count,
    startedAt: snapshot.startedAt,
    computer: snapshot.computer,
    ...(snapshot.title ? { title: snapshot.title } : {}),
    open,
  };
}

export function isLiveEnabledFor(push: PushRegistration): boolean {
  return push.live?.enabled === true;
}

export function liveLevelFor(push: PushRegistration): LiveActivityLevel {
  return push.live?.level === "title" ? "title" : "basic";
}
