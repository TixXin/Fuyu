import type { PushKind, PushPlatform, PushRegistration, PushSessionRef } from "../../../../../packages/mobile-client/src/index.mjs";
import { ParamError } from "./model.ts";
import { readMutedSessions, readPrefsVersion, sanitizeMutedSessions } from "./pushPrefs.ts";

export const PUSH_KINDS: readonly PushKind[] = ["approval", "attention", "done", "error"];
const TOKEN = /^[A-Za-z0-9._:+/=-]{8,512}$/;
const B64URL = /^[A-Za-z0-9_-]+$/;

export interface RegisterParams {
  platform: PushPlatform;
  token: string;
  environment: "production" | "sandbox";
  language: "zh" | "en";
  kinds: PushKind[];
  mutedSessions?: PushSessionRef[];
  prefsVersion?: number;
}

export interface SetPrefsParams {
  kinds?: PushKind[];
  mutedSessions?: PushSessionRef[];
  prefsVersion?: number;
}

export function languageOf(value: unknown): "zh" | "en" {
  return typeof value === "string" && value.toLowerCase().startsWith("zh") ? "zh" : "en";
}

export function kindsOf(value: unknown): PushKind[] {
  if (value === undefined) return [...PUSH_KINDS];
  if (!Array.isArray(value)) throw new ParamError("kinds must list approval, attention, done or error");
  return PUSH_KINDS.filter((kind) => value.includes(kind));
}

export function readRegisterParams(params: Record<string, unknown>): RegisterParams {
  const platform = params.platform;
  if (platform !== "apns" && platform !== "fcm") throw new ParamError("platform must be apns or fcm");
  if (typeof params.token !== "string" || !TOKEN.test(params.token)) throw new ParamError("token must be the push token from the system");
  const environment = params.environment ?? "production";
  if (environment !== "production" && environment !== "sandbox") throw new ParamError("environment must be production or sandbox");
  const mutedSessions = readMutedSessions(params.mutedSessions);
  const prefsVersion = readPrefsVersion(params.prefsVersion);
  return {
    platform,
    token: params.token,
    environment,
    language: languageOf(params.language),
    kinds: kindsOf(params.kinds),
    ...(mutedSessions !== undefined ? { mutedSessions } : {}),
    ...(prefsVersion !== undefined ? { prefsVersion } : {}),
  };
}

export function readSetPrefsParams(params: Record<string, unknown>): SetPrefsParams {
  if (!params || typeof params !== "object" || Array.isArray(params)) {
    throw new ParamError("prefs must be an object");
  }
  const kinds = params.kinds === undefined ? undefined : kindsOf(params.kinds);
  const mutedSessions = readMutedSessions(params.mutedSessions);
  const prefsVersion = readPrefsVersion(params.prefsVersion);
  if (kinds === undefined && mutedSessions === undefined && prefsVersion === undefined) {
    throw new ParamError("at least one of kinds, mutedSessions or prefsVersion is required");
  }
  return {
    ...(kinds !== undefined ? { kinds } : {}),
    ...(mutedSessions !== undefined ? { mutedSessions } : {}),
    ...(prefsVersion !== undefined ? { prefsVersion } : {}),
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
  return {
    platform: record.platform as PushPlatform,
    environment: record.environment as "production" | "sandbox",
    language: record.language as "zh" | "en",
    kinds: PUSH_KINDS.filter((kind) => (record.kinds as unknown[]).includes(kind)),
    ...(mutedSessions !== undefined ? { mutedSessions } : {}),
    ...(prefsVersion !== undefined ? { prefsVersion } : {}),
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
