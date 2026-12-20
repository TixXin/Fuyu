import type {
  LiveActivityLevel,
  LiveActivityRegistration,
  PairedDevice,
  PushKind,
  PushLivePrefs,
  PushPlatform,
  PushRegistration,
  PushSessionRef,
} from "../../../../../packages/mobile-client/src/index.mjs";
import { ParamError } from "./model.ts";
import { readMutedSessions, readPrefsVersion, sanitizeMutedSessions } from "./pushPrefs.ts";

export const PUSH_KINDS: readonly PushKind[] = ["approval", "attention", "done", "error"];
const TOKEN = /^[A-Za-z0-9._:+/=-]{8,512}$/;
const ACTIVITY_ID = /^[A-Za-z0-9._:-]{4,128}$/;
const B64URL = /^[A-Za-z0-9_-]+$/;

export interface RegisterParams {
  platform: PushPlatform;
  token: string;
  environment: "production" | "sandbox";
  language: "zh" | "en";
  kinds: PushKind[];
  mutedSessions?: PushSessionRef[];
  prefsVersion?: number;
  live?: PushLivePrefs;
}

export interface SetPrefsParams {
  kinds?: PushKind[];
  mutedSessions?: PushSessionRef[];
  prefsVersion?: number;
  live?: PushLivePrefs;
}

export interface LiveTokenParams {
  activityId: string;
  token: string;
  environment: "production" | "sandbox";
  frequentPushes?: boolean;
}

export function languageOf(value: unknown): "zh" | "en" {
  return typeof value === "string" && value.toLowerCase().startsWith("zh") ? "zh" : "en";
}

export function kindsOf(value: unknown): PushKind[] {
  if (value === undefined) return [...PUSH_KINDS];
  if (!Array.isArray(value)) throw new ParamError("kinds must list approval, attention, done or error");
  return PUSH_KINDS.filter((kind) => value.includes(kind));
}

export function readLivePrefs(value: unknown): PushLivePrefs | undefined {
  if (value === undefined) return undefined;
  if (!value || typeof value !== "object" || Array.isArray(value)) {
    throw new ParamError("live must be an object");
  }
  const record = value as Record<string, unknown>;
  if (typeof record.enabled !== "boolean") {
    throw new ParamError("live.enabled must be a boolean");
  }
  const level: LiveActivityLevel = record.level === "title" ? "title" : "basic";
  if (record.level !== undefined && record.level !== "basic" && record.level !== "title") {
    throw new ParamError("live.level must be basic or title");
  }
  const supported = typeof record.supported === "boolean" ? record.supported : undefined;
  return { enabled: record.enabled, level, ...(supported !== undefined ? { supported } : {}) };
}

function sanitizeLivePrefs(value: unknown): PushLivePrefs | undefined {
  if (!value || typeof value !== "object" || Array.isArray(value)) return undefined;
  const record = value as Record<string, unknown>;
  if (typeof record.enabled !== "boolean") return undefined;
  const level: LiveActivityLevel = record.level === "title" ? "title" : "basic";
  const supported = typeof record.supported === "boolean" ? record.supported : undefined;
  return { enabled: record.enabled, level, ...(supported !== undefined ? { supported } : {}) };
}

function sanitizeLiveActivity(value: unknown): LiveActivityRegistration | undefined {
  if (!value || typeof value !== "object" || Array.isArray(value)) return undefined;
  const record = value as Partial<LiveActivityRegistration>;
  const valid = typeof record.activityId === "string" && ACTIVITY_ID.test(record.activityId)
    && (record.environment === "production" || record.environment === "sandbox")
    && typeof record.grant === "string" && record.grant.startsWith("g1.") && record.grant.length <= 2048
    && typeof record.salt === "string" && B64URL.test(record.salt)
    && typeof record.gateway === "string"
    && Number.isFinite(record.expiresAt) && Number.isFinite(record.registeredAt);
  if (!valid) return undefined;
  return {
    activityId: record.activityId as string,
    environment: record.environment as "production" | "sandbox",
    grant: record.grant as string,
    salt: record.salt as string,
    gateway: record.gateway as string,
    expiresAt: record.expiresAt as number,
    registeredAt: record.registeredAt as number,
    ...(typeof record.frequentPushes === "boolean" ? { frequentPushes: record.frequentPushes } : {}),
  };
}

export function readLiveTokenParams(params: Record<string, unknown>): LiveTokenParams {
  if (!params || typeof params !== "object" || Array.isArray(params)) {
    throw new ParamError("liveToken params must be an object");
  }
  const activityId = typeof params.activityId === "string" ? params.activityId.trim() : "";
  if (!ACTIVITY_ID.test(activityId)) {
    throw new ParamError("activityId is invalid");
  }
  const token = typeof params.token === "string" ? params.token.trim() : "";
  if (token !== "" && !TOKEN.test(token)) {
    throw new ParamError("token must be empty or a valid push token");
  }
  const environment = params.environment ?? "production";
  if (environment !== "production" && environment !== "sandbox") {
    throw new ParamError("environment must be production or sandbox");
  }
  const frequentPushes = typeof params.frequentPushes === "boolean" ? params.frequentPushes : undefined;
  return { activityId, token, environment, ...(frequentPushes !== undefined ? { frequentPushes } : {}) };
}

export function readRegisterParams(params: Record<string, unknown>): RegisterParams {
  const platform = params.platform;
  if (platform !== "apns" && platform !== "fcm") throw new ParamError("platform must be apns or fcm");
  if (typeof params.token !== "string" || !TOKEN.test(params.token)) throw new ParamError("token must be the push token from the system");
  const environment = params.environment ?? "production";
  if (environment !== "production" && environment !== "sandbox") throw new ParamError("environment must be production or sandbox");
  const mutedSessions = readMutedSessions(params.mutedSessions);
  const prefsVersion = readPrefsVersion(params.prefsVersion);
  const live = readLivePrefs(params.live);
  return {
    platform,
    token: params.token,
    environment,
    language: languageOf(params.language),
    kinds: kindsOf(params.kinds),
    ...(mutedSessions !== undefined ? { mutedSessions } : {}),
    ...(prefsVersion !== undefined ? { prefsVersion } : {}),
    ...(live !== undefined ? { live } : {}),
  };
}

export function readSetPrefsParams(params: Record<string, unknown>): SetPrefsParams {
  if (!params || typeof params !== "object" || Array.isArray(params)) {
    throw new ParamError("prefs must be an object");
  }
  const kinds = params.kinds === undefined ? undefined : kindsOf(params.kinds);
  const mutedSessions = readMutedSessions(params.mutedSessions);
  const prefsVersion = readPrefsVersion(params.prefsVersion);
  const live = readLivePrefs(params.live);
  if (kinds === undefined && mutedSessions === undefined && prefsVersion === undefined && live === undefined) {
    throw new ParamError("at least one of kinds, mutedSessions, prefsVersion or live is required");
  }
  return {
    ...(kinds !== undefined ? { kinds } : {}),
    ...(mutedSessions !== undefined ? { mutedSessions } : {}),
    ...(prefsVersion !== undefined ? { prefsVersion } : {}),
    ...(live !== undefined ? { live } : {}),
  };
}

export function readRegistration(value: unknown): PushRegistration | null {
  const record = value as Partial<PushRegistration> | null | undefined;
  if (!record || typeof record !== "object") return null;
  const valid = (record.platform === "apns" || record.platform === "fcm")
    && (record.environment === "production" || record.environment === "sandbox")
    && (record.language === "zh" || record.language === "en")
    && Array.isArray(record.kinds)
    && typeof record.grant === "string" && record.grant.startsWith("g1.") && record.grant.length <= 2048
    && typeof record.salt === "string" && B64URL.test(record.salt)
    && typeof record.gateway === "string"
    && Number.isFinite(record.expiresAt) && Number.isFinite(record.registeredAt);
  if (!valid) return null;
  const mutedSessions = sanitizeMutedSessions(record.mutedSessions);
  const prefsVersion = Number.isInteger(record.prefsVersion) && (record.prefsVersion as number) >= 1 ? (record.prefsVersion as number) : undefined;
  const live = sanitizeLivePrefs(record.live);
  const liveActivity = sanitizeLiveActivity(record.liveActivity);
  return {
    platform: record.platform as PushPlatform,
    environment: record.environment as "production" | "sandbox",
    language: record.language as "zh" | "en",
    kinds: PUSH_KINDS.filter((kind) => (record.kinds as unknown[]).includes(kind)),
    ...(mutedSessions !== undefined ? { mutedSessions } : {}),
    ...(prefsVersion !== undefined ? { prefsVersion } : {}),
    ...(live !== undefined ? { live } : {}),
    ...(liveActivity !== undefined ? { liveActivity } : {}),
    grant: record.grant as string,
    salt: record.salt as string,
    gateway: record.gateway as string,
    expiresAt: record.expiresAt as number,
    registeredAt: record.registeredAt as number,
  };
}

export function activeRegistration(push: PushRegistration | undefined, gateway: string, now: number): PushRegistration | null {
  return push && gateway && push.gateway === gateway && push.expiresAt > now ? push : null;
}

export function createPushNeedTracker(options: {
  devices: () => PairedDevice[];
  gatewayUrl: () => string | null;
  now: () => number;
  isErrorEnabled: (push: PushRegistration) => boolean;
  isSessionEnabled: (push: PushRegistration) => boolean;
  isLiveEnabled: (push: PushRegistration) => boolean;
  onNeedsQuota?: (needed: boolean) => void;
  onNeedsActivity?: (needed: boolean) => void;
}) {
  let quotaNeeded: boolean | null = null;
  let activityNeeded: boolean | null = null;

  function activePushes(): PushRegistration[] {
    const gatewayUrl = options.gatewayUrl();
    if (!gatewayUrl) return [];
    const at = options.now();
    return options.devices().flatMap((device) => {
      const push = activeRegistration(device.push, gatewayUrl, at);
      return push ? [push] : [];
    });
  }

  const wantsQuota = () => activePushes().some(options.isErrorEnabled);
  const wantsActivity = () => activePushes().some(options.isLiveEnabled);
  const wantsSessions = () => activePushes().some((push) => options.isSessionEnabled(push) || options.isLiveEnabled(push));

  function sync(): void {
    const q = wantsQuota();
    if (q !== quotaNeeded) {
      quotaNeeded = q;
      options.onNeedsQuota?.(q);
    }
    const a = wantsActivity();
    if (a !== activityNeeded) {
      activityNeeded = a;
      options.onNeedsActivity?.(a);
    }
  }

  function stop(): void {
    if (quotaNeeded !== false) {
      quotaNeeded = false;
      options.onNeedsQuota?.(false);
    }
    if (activityNeeded !== false) {
      activityNeeded = false;
      options.onNeedsActivity?.(false);
    }
  }

  return { wantsQuota, wantsActivity, wantsSessions, sync, stop };
}
