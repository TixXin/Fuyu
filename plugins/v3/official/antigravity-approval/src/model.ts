export const METHODS = { state: "state", setConfig: "setConfig" } as const;
export const TOPICS = { state: "state" } as const;
export const MAX_RECENT = 6;

export type Verdict = "allow" | "deny" | "ask" | "skipped";

export interface ApprovalConfig {
  enabled: boolean;
  skipReadOnly: boolean;
  followCliRules: boolean;
}

export const DEFAULT_CONFIG: ApprovalConfig = { enabled: true, skipReadOnly: true, followCliRules: true };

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

export function normalizeConfig(raw: unknown, base: ApprovalConfig = DEFAULT_CONFIG): ApprovalConfig {
  const source = typeof raw === "object" && raw !== null ? (raw as Partial<Record<keyof ApprovalConfig, unknown>>) : {};
  const flag = (key: keyof ApprovalConfig) => (typeof source[key] === "boolean" ? (source[key] as boolean) : base[key]);
  return { enabled: flag("enabled"), skipReadOnly: flag("skipReadOnly"), followCliRules: flag("followCliRules") };
}

export function remember(recent: RecentCall[], call: RecentCall): RecentCall[] {
  return [{ ...call, command: call.command.slice(0, 200) }, ...recent].slice(0, MAX_RECENT);
}
