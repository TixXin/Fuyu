export const METHODS = { state: "state", setConfig: "setConfig" } as const;
export const TOPICS = { state: "state" } as const;
export const MAX_RECENT = 6;

export type Verdict = "allow" | "deny" | "ask" | "skipped";

export type ApprovalMode = "turbo" | "strict";

export interface ApprovalConfig {
  mode: ApprovalMode;
  skipReadOnly: boolean;
  followCliRules: boolean;
  allowPrefixes: string[];
}

export const DEFAULT_CONFIG: ApprovalConfig = { mode: "turbo", skipReadOnly: true, followCliRules: true, allowPrefixes: [] };
export const MAX_PREFIXES = 50;
export const MAX_PREFIX_LENGTH = 200;

export interface RecentCall {
  at: number;
  command: string;
  verdict: Verdict;
}

export type ProblemCode = "no-antigravity" | "no-approvals" | "start-failed";

export interface ApprovalState {
  config: ApprovalConfig;
  installed: boolean;
  problem: ProblemCode | null;
  recent: RecentCall[];
  updatedAt: number;
}

export function normalizePrefixes(raw: unknown): string[] | null {
  if (!Array.isArray(raw)) return null;
  const seen = new Set<string>();
  for (const item of raw) {
    if (typeof item !== "string") continue;
    const prefix = item.trim().replace(/\s+/g, " ");
    if (prefix && prefix.length <= MAX_PREFIX_LENGTH) seen.add(prefix);
    if (seen.size >= MAX_PREFIXES) break;
  }
  return [...seen];
}

function modeOf(source: Record<string, unknown>, base: ApprovalMode): ApprovalMode {
  if (source.mode === "turbo" || source.mode === "strict") return source.mode;
  if (typeof source.enabled === "boolean") return source.enabled ? "strict" : "turbo";
  return base;
}

export function normalizeConfig(raw: unknown, base: ApprovalConfig = DEFAULT_CONFIG): ApprovalConfig {
  const source = typeof raw === "object" && raw !== null ? (raw as Record<string, unknown>) : {};
  const flag = (key: "skipReadOnly" | "followCliRules") => (typeof source[key] === "boolean" ? (source[key] as boolean) : base[key]);
  return {
    mode: modeOf(source, base.mode),
    skipReadOnly: flag("skipReadOnly"),
    followCliRules: flag("followCliRules"),
    allowPrefixes: normalizePrefixes(source.allowPrefixes) ?? base.allowPrefixes,
  };
}

export function remember(recent: RecentCall[], call: RecentCall): RecentCall[] {
  return [{ ...call, command: call.command.slice(0, 200) }, ...recent].slice(0, MAX_RECENT);
}
