import { folderName, providerName } from "../agents.ts";

export const SESSION_SEARCH_THRESHOLD = 15;

export type SearchableSession = {
  title: string | null;
  cwd: string | null;
  provider: string;
  remoteHost?: string | null;
};

export type SingleHomeViewState =
  | { kind: "ready"; refreshError: null | "error" | "timeout" }
  | { kind: "empty" }
  | { kind: "loading" }
  | { kind: "error"; timedOut: boolean }
  | { kind: "outdated" }
  | { kind: "offline" };

export type MultiHomeViewState =
  | { kind: "all-offline"; connecting: boolean }
  | { kind: "list" };

export type SingleOfflineNotice =
  | { kind: "none" }
  | { kind: "connecting"; slow: boolean }
  | { kind: "revoked" }
  | { kind: "offline" };

export type MultiOfflineBanner =
  | { kind: "none" }
  | { kind: "connecting" }
  | { kind: "all-revoked" }
  | { kind: "offline"; revokedCount: number };

export type ComputerFooterState = "none" | "loading" | "error" | "timeout" | "outdated" | "offline" | "empty";

const OUTDATED_CODES = new Set(["UNKNOWN_METHOD", "METHOD_NOT_FOUND", "NOT_DECLARED"]);

export function isRevokedError(error: string | undefined | null): boolean {
  return error === "NOT_PAIRED";
}

export function isOutdatedSessionError(code: string | undefined | null): boolean {
  return Boolean(code && OUTDATED_CODES.has(code));
}

export function resolveSingleOfflineNotice(input: {
  state: string;
  error: string | null;
  connectingSlow: boolean;
}): SingleOfflineNotice {
  if (input.state === "online") return { kind: "none" };
  if (input.state === "connecting") return { kind: "connecting", slow: input.connectingSlow };
  if (isRevokedError(input.error)) return { kind: "revoked" };
  return { kind: "offline" };
}

export function resolveMultiOfflineBanner(computers: readonly { state: string; error?: string | null }[]): MultiOfflineBanner {
  if (!computers.length || computers.some((item) => item.state === "online")) return { kind: "none" };
  if (computers.some((item) => item.state === "connecting")) return { kind: "connecting" };
  const revokedCount = computers.filter((item) => isRevokedError(item.error)).length;
  if (revokedCount === computers.length) return { kind: "all-revoked" };
  return { kind: "offline", revokedCount };
}

export function shouldShowSessionSearch(totalCount: number, query: string): boolean {
  return totalCount > SESSION_SEARCH_THRESHOLD || query.trim().length > 0;
}

export function matchesSessionQuery(session: SearchableSession, query: string): boolean {
  const normalized = query.trim().toLowerCase();
  if (!normalized) return true;
  const tokens = normalized.split(/\s+/).filter(Boolean);
  const fields = [
    session.title ?? "",
    folderName(session.cwd) ?? "",
    session.cwd ?? "",
    providerName(session.provider),
    session.provider,
    session.remoteHost ?? "",
  ].map((value) => value.toLowerCase());
  return tokens.every((token) => fields.some((field) => field.includes(token)));
}

export function filterSessions<T extends SearchableSession>(sessions: readonly T[], query: string): T[] {
  if (!query.trim()) return [...sessions];
  return sessions.filter((item) => matchesSessionQuery(item, query));
}

export function resolveSingleHomeState(input: {
  online: boolean;
  hasAnswer: boolean;
  sessionCount: number;
  error: string | null;
  timedOut: boolean;
}): SingleHomeViewState {
  const { online, hasAnswer, sessionCount, error, timedOut } = input;
  if (hasAnswer && sessionCount > 0) {
    const refreshError = online ? (error ? "error" : timedOut ? "timeout" : null) : null;
    return { kind: "ready", refreshError };
  }
  if (!online) return { kind: "offline" };
  if (isOutdatedSessionError(error)) return { kind: "outdated" };
  if (error) return { kind: "error", timedOut: false };
  if (timedOut) return { kind: "error", timedOut: true };
  if (hasAnswer && sessionCount === 0) return { kind: "empty" };
  return { kind: "loading" };
}

export function resolveMultiHomeState(input: {
  computers: readonly { state: string }[];
  hasAnySessions: boolean;
}): MultiHomeViewState {
  const anyOnline = input.computers.some((item) => item.state === "online");
  if (!anyOnline && !input.hasAnySessions) {
    return { kind: "all-offline", connecting: input.computers.some((item) => item.state === "connecting") };
  }
  return { kind: "list" };
}

export function resolveComputerFooterState(input: {
  live: boolean;
  known: boolean;
  sessionCount: number;
  error: string | null;
  timedOut: boolean;
  revoked?: boolean;
}): ComputerFooterState {
  const { live, known, sessionCount, error, timedOut, revoked = false } = input;
  if (sessionCount > 0) return "none";
  if (!live) return revoked ? "none" : known ? "empty" : "offline";
  if (isOutdatedSessionError(error)) return "outdated";
  if (error) return "error";
  if (timedOut) return "timeout";
  if (!known) return "loading";
  return "empty";
}
