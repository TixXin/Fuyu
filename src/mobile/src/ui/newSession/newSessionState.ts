import type { TextKey } from "../../i18n/zh.ts";

export const NEW_SESSION_ENABLED = false;
export const NEW_SESSION_ROUTE = "/new-session";
export const NEW_SESSION_PENDING_TIMEOUT_MS = 30_000;
export const NEW_SESSION_MAX_TEXT_BYTES = 32 * 1024;

export type NewSessionPermissionMode = "default" | "plan" | "acceptEdits";

export type NewSessionDirOption = {
  id: string;
  label: string;
  path: string;
};

export type NewSessionAgentOption = {
  provider: string;
  permissionModes: NewSessionPermissionMode[];
  effortOptions?: string[];
};

export type NewSessionLimits = {
  minIntervalMs: number;
  perTenMinutes: number;
  perDay: number;
  maxRunning: number;
};

export type NewSessionOptions = {
  allowed: true;
  dirs: NewSessionDirOption[];
  agents: NewSessionAgentOption[];
  limits?: NewSessionLimits;
};

export type NewSessionLaunchResult =
  | { accepted: true; provider: string; sessionId: string; pending?: boolean }
  | { accepted: false; errorCode: string; message?: string; retryAfterMs?: number };

export type NewSessionLogItem = {
  at: number;
  dirLabel: string;
  provider: string;
  permissionMode: string;
  accepted: boolean;
  pending: boolean;
  errorCode?: string;
};

const VALID_MODES = new Set<NewSessionPermissionMode>(["default", "plan", "acceptEdits"]);

export function supportsNewSessionFeature(about: { features?: unknown; methods?: unknown } | null | undefined): boolean {
  if (!about) return false;
  const features = Array.isArray(about.features) ? about.features : [];
  const methods = Array.isArray(about.methods) ? about.methods : [];
  return (
    features.includes("agents.newSession")
    && methods.includes("agents.newSessionOptions")
    && methods.includes("agents.newSession")
  );
}

export function parseNewSessionOptions(raw: unknown): NewSessionOptions | null {
  if (!raw || typeof raw !== "object" || Array.isArray(raw)) return null;
  const record = raw as Record<string, unknown>;
  if (record.allowed !== true) return null;
  const rawDirs = Array.isArray(record.dirs) ? record.dirs : [];
  const dirs: NewSessionDirOption[] = [];
  for (const item of rawDirs) {
    if (!item || typeof item !== "object" || Array.isArray(item)) continue;
    const d = item as Record<string, unknown>;
    if (typeof d.id === "string" && d.id.trim() && typeof d.label === "string" && typeof d.path === "string") {
      dirs.push({ id: d.id.trim(), label: d.label.trim() || d.path, path: d.path });
    }
  }
  const rawAgents = Array.isArray(record.agents) ? record.agents : [];
  const agents: NewSessionAgentOption[] = [];
  for (const item of rawAgents) {
    if (!item || typeof item !== "object" || Array.isArray(item)) continue;
    const a = item as Record<string, unknown>;
    if (typeof a.provider !== "string" || !a.provider.trim()) continue;
    const modes = (Array.isArray(a.permissionModes) ? a.permissionModes : []).filter(
      (mode): mode is NewSessionPermissionMode => typeof mode === "string" && VALID_MODES.has(mode as NewSessionPermissionMode),
    );
    if (modes.length === 0) continue;
    const effortOptions = Array.isArray(a.effortOptions)
      ? a.effortOptions.filter((e): e is string => typeof e === "string" && e.trim().length > 0)
      : undefined;
    agents.push({
      provider: a.provider.trim(),
      permissionModes: modes,
      ...(effortOptions && effortOptions.length > 0 ? { effortOptions } : {}),
    });
  }
  if (dirs.length === 0 || agents.length === 0) return null;
  const rawLimits = record.limits && typeof record.limits === "object" && !Array.isArray(record.limits)
    ? (record.limits as Record<string, unknown>)
    : null;
  const limits =
    rawLimits
    && typeof rawLimits.minIntervalMs === "number"
    && typeof rawLimits.perTenMinutes === "number"
    && typeof rawLimits.perDay === "number"
    && typeof rawLimits.maxRunning === "number"
      ? {
          minIntervalMs: rawLimits.minIntervalMs,
          perTenMinutes: rawLimits.perTenMinutes,
          perDay: rawLimits.perDay,
          maxRunning: rawLimits.maxRunning,
        }
      : undefined;
  return { allowed: true, dirs, agents, ...(limits ? { limits } : {}) };
}

export function shouldShowNewSessionEntry(
  options: NewSessionOptions | null | undefined,
  enabled: boolean = NEW_SESSION_ENABLED,
): boolean {
  return enabled && Boolean(options && options.dirs.length > 0 && options.agents.length > 0);
}

export function utf8ByteLength(text: string): number {
  return new TextEncoder().encode(text).byteLength;
}

export function canSubmitNewSession(input: {
  online: boolean;
  submitting: boolean;
  dirId: string | null;
  provider: string | null;
  text: string;
  enabled?: boolean;
}): boolean {
  const enabled = input.enabled ?? NEW_SESSION_ENABLED;
  if (!enabled || !input.online || input.submitting) return false;
  if (!input.dirId || !input.provider) return false;
  if (!input.text.trim()) return false;
  return utf8ByteLength(input.text) <= NEW_SESSION_MAX_TEXT_BYTES;
}

export function generateNewSessionClientId(now: () => number = Date.now, random: () => number = Math.random): string {
  const part = Math.floor(random() * 0xffffffff)
    .toString(16)
    .padStart(8, "0");
  return `ns-${now().toString(36)}-${part}`.slice(0, 64);
}

export type GuardedSubmitOutcome =
  | { ok: true; result: NewSessionLaunchResult }
  | { ok: false; reason: "disabled" | "offline" | "auth-cancelled" };

export async function submitNewSessionGuarded(input: {
  enabled?: boolean;
  online: boolean;
  authenticate: (promptMessage: string, cancelLabel: string) => Promise<boolean>;
  promptMessage: string;
  cancelLabel: string;
  request: (method: "agents.newSession", params: {
    dirId: string;
    provider: string;
    text: string;
    permissionMode: NewSessionPermissionMode;
    clientId: string;
  }) => Promise<NewSessionLaunchResult>;
  payload: {
    dirId: string;
    provider: string;
    text: string;
    permissionMode: NewSessionPermissionMode;
    clientId: string;
  };
}): Promise<GuardedSubmitOutcome> {
  const enabled = input.enabled ?? NEW_SESSION_ENABLED;
  if (!enabled) return { ok: false, reason: "disabled" };
  if (!input.online) return { ok: false, reason: "offline" };
  const verified = await input.authenticate(input.promptMessage, input.cancelLabel);
  if (!verified) return { ok: false, reason: "auth-cancelled" };
  const result = await input.request("agents.newSession", input.payload);
  return { ok: true, result };
}

export function formatRetrySeconds(retryAfterMs: number | null | undefined): number {
  if (typeof retryAfterMs !== "number" || !Number.isFinite(retryAfterMs) || retryAfterMs <= 0) return 1;
  return Math.max(1, Math.ceil(retryAfterMs / 1000));
}

export function newSessionErrorTextKey(code: string | null | undefined): TextKey {
  switch (code) {
    case "NEW_SESSION_NOT_ALLOWED":
      return "newSessionErrNotAllowed";
    case "DEVICE_NOT_ALLOWED":
      return "newSessionErrDeviceNotAllowed";
    case "DIR_NOT_ALLOWED":
      return "newSessionErrDirNotAllowed";
    case "DIR_CHANGED":
      return "newSessionErrDirChanged";
    case "DIR_GONE":
      return "newSessionErrDirGone";
    case "DIR_NOT_TRUSTED":
      return "newSessionErrDirNotTrusted";
    case "AGENT_NOT_ALLOWED":
      return "newSessionErrAgentNotAllowed";
    case "AGENT_NOT_INSTALLED":
      return "newSessionErrAgentNotInstalled";
    case "PERMISSION_MODE_NOT_ALLOWED":
      return "newSessionErrPermissionNotAllowed";
    case "BAD_TEXT":
      return "newSessionErrBadText";
    case "BAD_PARAMS":
      return "newSessionErrBadParams";
    case "RATE_LIMITED":
      return "newSessionErrRateLimited";
    case "TOO_MANY_RUNNING":
      return "newSessionErrTooManyRunning";
    case "SPAWN_FAILED":
      return "newSessionErrSpawnFailed";
    case "DESKTOP_TOO_OLD":
    case "UNKNOWN_METHOD":
      return "newSessionErrDesktopTooOld";
    case "PERMISSION_DENIED":
      return "newSessionErrPermissionDenied";
    default:
      return "newSessionErrGeneric";
  }
}

export function parseNewSessionLog(raw: unknown): NewSessionLogItem[] {
  if (!raw || typeof raw !== "object" || Array.isArray(raw)) return [];
  const entries = (raw as { entries?: unknown }).entries;
  if (!Array.isArray(entries)) return [];
  const out: NewSessionLogItem[] = [];
  for (const item of entries) {
    if (!item || typeof item !== "object" || Array.isArray(item)) continue;
    const entry = item as Record<string, unknown>;
    if (typeof entry.at !== "number" || typeof entry.provider !== "string") continue;
    out.push({
      at: entry.at,
      dirLabel: typeof entry.dirLabel === "string" && entry.dirLabel ? entry.dirLabel : "—",
      provider: entry.provider,
      permissionMode: typeof entry.permissionMode === "string" ? entry.permissionMode : "default",
      accepted: entry.accepted === true,
      pending: entry.pending === true,
      ...(typeof entry.errorCode === "string" ? { errorCode: entry.errorCode } : {}),
    });
  }
  return out;
}
