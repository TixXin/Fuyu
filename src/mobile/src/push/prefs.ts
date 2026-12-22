import { readJson, writeJson } from "../core/storage.ts";

export const PUSH_PREFS_KEY = "fuyu.push.v1";
export const PUSH_KIND_NAMES = ["approval", "attention", "done", "error"] as const;
export const MAX_MUTED_SESSIONS = 200;
export type PushKindName = (typeof PUSH_KIND_NAMES)[number];
export type KindSwitches = Record<PushKindName, boolean>;
export type MutedSessionRef = { provider: string; sessionId: string };
export type LiveActivityLevel = "basic" | "title";
export type LiveActivityPrefs = { enabled: boolean; level: LiveActivityLevel };
export const PUSH_DEFAULTS_VERSION = 2;
export type PushPrefs = {
  version: number;
  enabled: boolean;
  asked: boolean;
  keepAlive: boolean;
  hideBody: boolean;
  promptDismissed: boolean;
  sawApproval: boolean;
  kinds: Record<string, KindSwitches>;
  mutedSessions: Record<string, MutedSessionRef[]>;
  live: Record<string, LiveActivityPrefs>;
  pendingUnregister: string[];
};

export const DEFAULT_LIVE_PREFS: LiveActivityPrefs = { enabled: true, level: "basic" };

export const DEFAULT_PREFS: PushPrefs = {
  version: PUSH_DEFAULTS_VERSION,
  enabled: true,
  asked: false,
  keepAlive: true,
  hideBody: false,
  promptDismissed: false,
  sawApproval: false,
  kinds: {},
  mutedSessions: {},
  live: {},
  pendingUnregister: [],
};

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

export function canonicalPushProvider(provider: string): string {
  const trimmed = provider.trim();
  if (!trimmed) return "";
  return PROVIDER_ALIASES[trimmed.toLowerCase()] ?? trimmed;
}

export function sessionMuteKey(provider: string, sessionId: string): string {
  return `${canonicalPushProvider(provider)}\u0000${sessionId}`;
}

function cleanMutedRef(value: unknown): MutedSessionRef | null {
  if (!value || typeof value !== "object" || Array.isArray(value)) return null;
  const record = value as Record<string, unknown>;
  const provider = typeof record.provider === "string" ? record.provider.trim() : "";
  const sessionId = typeof record.sessionId === "string" ? record.sessionId.trim() : "";
  if (!PROVIDER_RE.test(provider) || !SESSION_ID_RE.test(sessionId)) return null;
  if (provider.includes("..") || sessionId.includes("..")) return null;
  return { provider, sessionId };
}

function cleanMutedList(value: unknown): MutedSessionRef[] {
  if (!Array.isArray(value)) return [];
  const seen = new Set<string>();
  const out: MutedSessionRef[] = [];
  for (const item of value) {
    if (out.length >= MAX_MUTED_SESSIONS) break;
    const ref = cleanMutedRef(item);
    if (!ref) continue;
    const key = sessionMuteKey(ref.provider, ref.sessionId);
    if (seen.has(key)) continue;
    seen.add(key);
    out.push(ref);
  }
  return out;
}

export function allKinds(): KindSwitches {
  return { approval: true, attention: true, done: true, error: true };
}

function hasStoredRecord(value: unknown): boolean {
  return Boolean(value) && typeof value === "object" && !Array.isArray(value);
}

function storedVersion(value: unknown): number {
  const version = hasStoredRecord(value) ? (value as Record<string, unknown>).version : undefined;
  return typeof version === "number" && Number.isFinite(version) ? version : 0;
}

export function prefsNeedStamp(value: unknown): boolean {
  return storedVersion(value) < PUSH_DEFAULTS_VERSION;
}

export function readPrefs(value: unknown): PushPrefs {
  if (!hasStoredRecord(value)) return { ...DEFAULT_PREFS, kinds: {}, mutedSessions: {}, live: {}, pendingUnregister: [] };
  const current = storedVersion(value) >= PUSH_DEFAULTS_VERSION;
  const record = (value && typeof value === "object" ? value : {}) as Partial<Record<keyof PushPrefs, unknown>>;
  const kinds: Record<string, KindSwitches> = {};
  if (record.kinds && typeof record.kinds === "object") {
    for (const [id, raw] of Object.entries(record.kinds as Record<string, unknown>)) {
      const item = (raw && typeof raw === "object" ? raw : {}) as Partial<Record<PushKindName, unknown>>;
      kinds[id] = {
        approval: item.approval !== false,
        attention: item.attention !== false,
        done: item.done !== false,
        error: item.error !== false,
      };
    }
  }
  const mutedSessions: Record<string, MutedSessionRef[]> = {};
  if (record.mutedSessions && typeof record.mutedSessions === "object" && !Array.isArray(record.mutedSessions)) {
    for (const [id, raw] of Object.entries(record.mutedSessions as Record<string, unknown>)) {
      const list = cleanMutedList(raw);
      if (list.length > 0) mutedSessions[id] = list;
    }
  }
  const live: Record<string, LiveActivityPrefs> = {};
  if (record.live && typeof record.live === "object" && !Array.isArray(record.live)) {
    for (const [id, raw] of Object.entries(record.live as Record<string, unknown>)) {
      if (!raw || typeof raw !== "object" || Array.isArray(raw)) continue;
      const item = raw as Record<string, unknown>;
      live[id] = {
        enabled: item.enabled !== false,
        level: item.level === "title" ? "title" : "basic",
      };
    }
  }
  return {
    version: PUSH_DEFAULTS_VERSION,
    enabled: current ? record.enabled !== false : record.enabled === true,
    asked: current ? record.asked === true : true,
    keepAlive: current ? record.keepAlive !== false : record.keepAlive === true,
    hideBody: record.hideBody === true,
    promptDismissed: record.promptDismissed === true,
    sawApproval: record.sawApproval === true,
    kinds,
    mutedSessions,
    live,
    pendingUnregister: Array.isArray(record.pendingUnregister) ? record.pendingUnregister.filter((id): id is string => typeof id === "string") : [],
  };
}

export function livePrefsOf(prefs: PushPrefs, desktopId: string): LiveActivityPrefs {
  return prefs.live[desktopId] ?? DEFAULT_LIVE_PREFS;
}

export function withLivePrefs(current: PushPrefs, desktopId: string, patch: Partial<LiveActivityPrefs>): Partial<PushPrefs> {
  const before = livePrefsOf(current, desktopId);
  return {
    live: {
      ...current.live,
      [desktopId]: {
        enabled: patch.enabled ?? before.enabled,
        level: patch.level ?? before.level,
      },
    },
  };
}

export function switchesOf(prefs: PushPrefs, desktopId: string): KindSwitches {
  return prefs.kinds[desktopId] ?? allKinds();
}

export function kindsOf(prefs: PushPrefs, desktopId: string): PushKindName[] {
  const switches = switchesOf(prefs, desktopId);
  return PUSH_KIND_NAMES.filter((kind) => switches[kind]);
}

export function mutedSessionsOf(prefs: PushPrefs, desktopId: string): MutedSessionRef[] {
  return prefs.mutedSessions[desktopId] ?? [];
}

export function isSessionMutedInPrefs(prefs: PushPrefs, desktopId: string | null | undefined, provider: string, sessionId: string): boolean {
  if (!desktopId || !provider || !sessionId) return false;
  const list = mutedSessionsOf(prefs, desktopId);
  if (list.length === 0) return false;
  const needle = sessionMuteKey(provider, sessionId);
  return list.some((item) => sessionMuteKey(item.provider, item.sessionId) === needle);
}

export function toggleMutedSession(list: readonly MutedSessionRef[], provider: string, sessionId: string, muted: boolean): MutedSessionRef[] {
  const needle = sessionMuteKey(provider, sessionId);
  const filtered = list.filter((item) => sessionMuteKey(item.provider, item.sessionId) !== needle);
  if (!muted) return filtered;
  const ref = cleanMutedRef({ provider, sessionId });
  if (!ref) return filtered;
  return [...filtered, ref].slice(-MAX_MUTED_SESSIONS);
}

export function withMutedSession(current: PushPrefs, desktopId: string, ref: MutedSessionRef, muted: boolean): Partial<PushPrefs> {
  const nextList = toggleMutedSession(mutedSessionsOf(current, desktopId), ref.provider, ref.sessionId, muted);
  const nextMuted = { ...current.mutedSessions };
  if (nextList.length > 0) nextMuted[desktopId] = nextList;
  else delete nextMuted[desktopId];
  return { mutedSessions: nextMuted };
}

export function withoutMutedSessions(current: PushPrefs, desktopId: string): Partial<PushPrefs> {
  if (!current.mutedSessions[desktopId]?.length) return {};
  const nextMuted = { ...current.mutedSessions };
  delete nextMuted[desktopId];
  return { mutedSessions: nextMuted };
}

export type PrefsIo = { read: () => Promise<unknown>; write: (value: PushPrefs) => Promise<void> };

export const storagePrefsIo: PrefsIo = { read: () => readJson<unknown>(PUSH_PREFS_KEY), write: (value) => writeJson(PUSH_PREFS_KEY, value) };

export function createPrefsStore(io: PrefsIo = storagePrefsIo) {
  let value = DEFAULT_PREFS;
  let loading: Promise<PushPrefs> | null = null;
  let saving: Promise<void> = Promise.resolve();
  const listeners = new Set<() => void>();
  const emit = () => {
    for (const listener of listeners) listener();
  };
  const load = () => {
    loading ??= io.read().then(async (stored) => {
      value = readPrefs(stored);
      emit();
      if (prefsNeedStamp(stored)) {
        const snapshot = value;
        saving = saving.then(() => io.write(snapshot)).catch(() => undefined);
        await saving;
      }
      return value;
    }, () => {
      value = { ...value, enabled: false, keepAlive: false, hideBody: true };
      return value;
    });
    return loading;
  };
  return {
    get: () => value,
    load,
    subscribe(listener: () => void) {
      listeners.add(listener);
      return () => {
        listeners.delete(listener);
      };
    },
    async update(change: Partial<PushPrefs> | ((current: PushPrefs) => Partial<PushPrefs>)): Promise<PushPrefs> {
      await load();
      const patch = typeof change === "function" ? change(value) : change;
      value = { ...value, ...patch };
      const snapshot = value;
      emit();
      saving = saving.then(() => io.write(snapshot)).catch(() => undefined);
      await saving;
      return snapshot;
    },
  };
}

export type PrefsStore = ReturnType<typeof createPrefsStore>;
export const prefsStore = createPrefsStore();
