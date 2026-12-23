export const METHODS = { state: "state", setConfig: "setConfig" } as const;
export const TOPICS = { state: "state" } as const;
export const MAX_RECENT = 6;

export type Verdict = "allow" | "deny" | "ask" | "skipped" | "low" | "no-ai" | "unanswered";

export type ApprovalMode = "turbo" | "triage" | "strict";
export const MODES: readonly ApprovalMode[] = ["turbo", "triage", "strict"];

export interface ApprovalConfig {
  mode: ApprovalMode;
  skipReadOnly: boolean;
  followCliRules: boolean;
  allowPrefixes: string[];
  allowCloudAi: boolean;
}

export const DEFAULT_CONFIG: ApprovalConfig = { mode: "turbo", skipReadOnly: true, followCliRules: true, allowPrefixes: [], allowCloudAi: false };
export const STRICTEST_CONFIG: ApprovalConfig = { ...DEFAULT_CONFIG, mode: "strict", followCliRules: false };
export const MAX_PREFIXES = 50;
export const MAX_PREFIX_LENGTH = 200;

export interface RecentCall {
  at: number;
  command: string;
  verdict: Verdict;
}

export type ProblemCode = "no-antigravity" | "no-approvals" | "start-failed";

export interface AiState {
  ready: boolean;
  local: boolean;
}

export interface ApprovalState {
  config: ApprovalConfig;
  settingsLost: boolean;
  ai: AiState | null;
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

export function mergePrefixes(seen: readonly string[], typed: readonly string[], current: readonly string[]): string[] {
  const removed = new Set(seen.filter((prefix) => !typed.includes(prefix)));
  const added = typed.filter((prefix) => !seen.includes(prefix) && !current.includes(prefix));
  return normalizePrefixes([...current.filter((prefix) => !removed.has(prefix)), ...added]) ?? [];
}

function modeOf(source: Record<string, unknown>, base: ApprovalMode): ApprovalMode {
  if (MODES.includes(source.mode as ApprovalMode)) return source.mode as ApprovalMode;
  if (typeof source.enabled === "boolean") return source.enabled ? "strict" : "turbo";
  return base;
}

export function normalizeConfig(raw: unknown, base: ApprovalConfig = DEFAULT_CONFIG): ApprovalConfig {
  const source = typeof raw === "object" && raw !== null && !Array.isArray(raw) ? (raw as Record<string, unknown>) : {};
  const flag = (key: "skipReadOnly" | "followCliRules" | "allowCloudAi") => (typeof source[key] === "boolean" ? (source[key] as boolean) : base[key]);
  return {
    mode: modeOf(source, base.mode),
    skipReadOnly: flag("skipReadOnly"),
    followCliRules: flag("followCliRules"),
    allowPrefixes: normalizePrefixes(source.allowPrefixes) ?? [...base.allowPrefixes],
    allowCloudAi: flag("allowCloudAi"),
  };
}

export function errorReason(reason: unknown): string {
  const raw = reason instanceof Error ? reason.message : String(reason ?? "");
  return raw.trim() || "unknown error";
}

export async function commitConfigPatch(
  call: (method: string, params?: unknown) => Promise<ApprovalState>,
  before: ApprovalConfig,
  patch: Partial<ApprovalConfig>,
): Promise<{ ok: true; state: ApprovalState } | { ok: false; config: ApprovalConfig; error: string }> {
  try {
    const state = await call(METHODS.setConfig, patch);
    return { ok: true, state };
  } catch (reason) {
    return { ok: false, config: before, error: errorReason(reason) };
  }
}

export function remember(recent: RecentCall[], call: RecentCall): RecentCall[] {
  return [{ ...call, command: call.command.slice(0, 200) }, ...recent].slice(0, MAX_RECENT);
}
