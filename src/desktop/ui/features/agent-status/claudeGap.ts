import type { AgentUsage, AgentUsageErrorKind } from "../../lib/agent-usage/types";
import { hasUsageNumbers, liveUsage, type AgentUsages } from "./usage.ts";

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

export function watchesClaude(gap: ClaudeGap | null, askWhenStale: boolean): boolean {
  return askWhenStale && gap !== null && gap.error !== "rateLimited";
}

export type ClaudeReread = { claude: AgentUsage | null; askedAt: number; readAt: number };

export function withClaudeReread(usages: AgentUsages, reread: ClaudeReread | null): AgentUsages {
  if (!reread || usages.readAt === 0 || reread.askedAt < (usages.claudeAskedAt ?? usages.readAt)) return usages;
  return { ...usages, claude: reread.claude, readAt: Math.max(usages.readAt, reread.readAt) };
}
