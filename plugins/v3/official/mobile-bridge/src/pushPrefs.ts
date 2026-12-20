import type { GatewaySession, PushKind, PushRegistration, PushSessionRef } from "../../../../../packages/mobile-client/src/index.mjs";
import { ParamError } from "./model.ts";

export const FOREGROUND = "pushForeground";
export const VIEWING = "pushViewing";
export const MAX_MUTED_SESSIONS = 200;
export const PREFS_VERSION_V2 = 2;

const PROVIDER_RE = /^[A-Za-z0-9_.-]{1,64}$/;
const SESSION_ID_RE = /^[A-Za-z0-9_.:@/-]{1,200}$/;

const PROVIDER_ALIASES: Record<string, string> = {
  claude: "claudeCode",
  claudecode: "claudeCode",
  "claude-code": "claudeCode",
  agy: "antigravity",
  kimicode: "kimiCode",
  "kimi-code": "kimiCode",
  kimi: "kimiCode",
};

function isPlainObject(value: unknown): value is Record<string, unknown> {
  return Boolean(value) && typeof value === "object" && !Array.isArray(value);
}

const PARENT_SEG = `${String.fromCharCode(46)}${String.fromCharCode(46)}`;

function hasPathTraversal(text: string): boolean {
  return text.split(/[\\/]/).includes(PARENT_SEG);
}

export function canonicalPushProvider(provider: string): string {
  const trimmed = provider.trim();
  if (!trimmed) return "";
  return PROVIDER_ALIASES[trimmed.toLowerCase()] ?? trimmed;
}

export function sessionMuteKey(ref: { provider: string; sessionId: string }): string {
  return `${canonicalPushProvider(ref.provider)}\u0000${ref.sessionId}`;
}

export function readSessionRef(value: unknown, label = "session"): PushSessionRef {
  if (!isPlainObject(value)) throw new ParamError(`${label} must be an object with provider and sessionId`);
  const { provider, sessionId } = value;
  if (typeof provider !== "string" || !PROVIDER_RE.test(provider) || hasPathTraversal(provider)) {
    throw new ParamError(`${label}.provider is invalid`);
  }
  if (typeof sessionId !== "string" || !SESSION_ID_RE.test(sessionId) || hasPathTraversal(sessionId)) {
    throw new ParamError(`${label}.sessionId is invalid`);
  }
  return { provider, sessionId };
}

export function readMutedSessions(value: unknown): PushSessionRef[] | undefined {
  if (value === undefined) return undefined;
  if (!Array.isArray(value)) throw new ParamError("mutedSessions must be an array");
  if (value.length > MAX_MUTED_SESSIONS) throw new ParamError(`mutedSessions accepts at most ${MAX_MUTED_SESSIONS} entries`);
  const seen = new Set<string>();
  const out: PushSessionRef[] = [];
  for (const item of value) {
    const ref = readSessionRef(item, "mutedSessions[]");
    const key = sessionMuteKey(ref);
    if (seen.has(key)) continue;
    seen.add(key);
    out.push(ref);
  }
  return out;
}

export function sanitizeMutedSessions(value: unknown): PushSessionRef[] | undefined {
  if (!Array.isArray(value)) return undefined;
  const seen = new Set<string>();
  const out: PushSessionRef[] = [];
  for (const item of value) {
    if (out.length >= MAX_MUTED_SESSIONS) break;
    try {
      const ref = readSessionRef(item);
      const key = sessionMuteKey(ref);
      if (seen.has(key)) continue;
      seen.add(key);
      out.push(ref);
    } catch {
      continue;
    }
  }
  return out;
}

export function readViewing(value: unknown): PushSessionRef | null | undefined {
  if (value === undefined) return undefined;
  if (value === null) return null;
  return readSessionRef(value, "viewing");
}

export function readPrefsVersion(value: unknown): number | undefined {
  if (value === undefined) return undefined;
  if (!Number.isInteger(value) || (value as number) < 1 || (value as number) > 10) {
    throw new ParamError("prefsVersion must be a small positive integer");
  }
  return value as number;
}

export function kindEnabledFor(push: PushRegistration, kind: PushKind): boolean {
  if (push.kinds.includes(kind)) return true;
  if (kind === "attention" && push.prefsVersion !== PREFS_VERSION_V2 && push.kinds.includes("done")) return true;
  return false;
}

export function isSessionMuted(push: PushRegistration | null | undefined, target?: PushSessionRef | null): boolean {
  if (!push?.mutedSessions?.length || !target) return false;
  const needle = sessionMuteKey(target);
  return push.mutedSessions.some((item) => sessionMuteKey(item) === needle);
}

export function shouldSuppressForMute(
  push: PushRegistration | null | undefined,
  kind: PushKind,
  target?: PushSessionRef | null,
): boolean {
  if (kind === "approval") return false;
  return isSessionMuted(push, target);
}

export function isAway(sessions: GatewaySession[], deviceId: string): boolean {
  const live = sessions.filter((session) => session.deviceId === deviceId);
  return live.length === 0 || live.every((session) => session.data.get(FOREGROUND) === false);
}

export function shouldSuppressForPresence(sessions: GatewaySession[], deviceId: string, target?: PushSessionRef | null): boolean {
  const live = sessions.filter((session) => session.deviceId === deviceId);
  if (live.length === 0) return false;
  const foreground = live.filter((session) => session.data.get(FOREGROUND) !== false);
  if (foreground.length === 0) return false;
  const viewedKeys: string[] = [];
  for (const session of foreground) {
    const viewing = session.data.get(VIEWING) as PushSessionRef | undefined;
    if (!viewing || typeof viewing.provider !== "string" || typeof viewing.sessionId !== "string") {
      return true;
    }
    viewedKeys.push(sessionMuteKey(viewing));
  }
  if (!target) return true;
  const needle = sessionMuteKey(target);
  return viewedKeys.includes(needle);
}
