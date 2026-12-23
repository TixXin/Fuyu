import type { FetchFailure, FetchFailureKind, FetchProblem, WeatherProblemKind } from "./types.ts";

const BLOCKED_CODES = new Set(["undeclared-network", "ERR_ACCESS_DENIED"]);
const NO_CONNECTION_CODES = new Set([
  "dns-failed",
  "timeout",
  "ENOTFOUND",
  "EAI_AGAIN",
  "ENETDOWN",
  "ENETUNREACH",
  "EHOSTDOWN",
  "EHOSTUNREACH",
  "EADDRNOTAVAIL",
  "ECONNREFUSED",
  "ECONNRESET",
  "ETIMEDOUT",
  "EPIPE",
  "UND_ERR_CONNECT_TIMEOUT",
  "UND_ERR_HEADERS_TIMEOUT",
  "UND_ERR_SOCKET",
]);

export class SourcesFailed extends Error {
  readonly failures: FetchFailure[];

  constructor(message: string, failures: FetchFailure[]) {
    super(message);
    this.name = "SourcesFailed";
    this.failures = failures;
  }
}

export function httpError(label: string, status: number): Error {
  return Object.assign(new Error(`${label} HTTP ${status}`.trim()), { code: `HTTP ${status}` });
}

function codeOf(error: unknown): string | null {
  const { name, code, cause } = (error ?? {}) as { name?: unknown; code?: unknown; cause?: unknown };
  if (name === "TimeoutError") return "timeout";
  if (typeof code === "string" && code) return code;
  return cause ? codeOf(cause) : null;
}

function kindOf(code: string | null): FetchFailureKind {
  if (code && BLOCKED_CODES.has(code)) return "blocked";
  if (code && NO_CONNECTION_CODES.has(code)) return "noConnection";
  return "source";
}

export function failureOf(source: string, error: unknown): FetchFailure {
  const code = codeOf(error);
  return { source, kind: kindOf(code), code };
}

export function problemKind(failures: FetchFailure[]): WeatherProblemKind {
  const reached = failures.some((item) => item.kind === "source");
  const counted = reached ? failures.filter((item) => item.kind !== "noConnection") : failures;
  const count = (kind: FetchFailureKind) => counted.filter((item) => item.kind === kind).length;
  const main = counted.reduce<FetchFailureKind>(
    (best, item) => (count(item.kind) > count(best) ? item.kind : best),
    counted[0]?.kind ?? "source",
  );
  if (main === "blocked") return "blocked";
  if (main === "source") return "failed";
  return failures.length > 1 ? "offline" : "unreachable";
}

export function problemFrom(error: unknown): FetchProblem {
  const failures = error instanceof SourcesFailed ? error.failures : [];
  return { kind: problemKind(failures), failures };
}
