import type { AgentUsage, AgentUsageErrorKind } from "../../lib/agent-usage/types";
import { hasUsageNumbers, liveUsage } from "./usage.ts";

export const CLAUDE_LOGIN_COMMAND = "claude auth login";

export type ClaudeGapReason = "signIn" | "offline" | "failed" | "expired" | "noData";

export type ClaudeGap = { reason: ClaudeGapReason; error: AgentUsageErrorKind | null };

const REASONS: Partial<Record<AgentUsageErrorKind, ClaudeGapReason>> = {
  noCredentials: "signIn",
  loginRequired: "signIn",
  noProxy: "offline",
  network: "offline",
};

export function claudeGap(usage: AgentUsage | null, now: number): ClaudeGap | null {
  if (now === 0 || (usage && hasUsageNumbers(liveUsage(usage, now)))) return null;
  const error = usage?.error?.kind ?? null;
  if (error) return { reason: REASONS[error] ?? "failed", error };
  return { reason: hasUsageNumbers(usage) ? "expired" : "noData", error };
}

export type ClaudeRecheck = "none" | "read" | "ask";

export function claudeRecheck(gap: ClaudeGap | null): ClaudeRecheck {
  if (!gap || gap.error === "rateLimited") return "none";
  return gap.reason === "signIn" ? "read" : "ask";
}
