import { readJson, writeJson } from "../../../lib/storage.ts";
import type { AgentUsage, UsageWindow } from "../api";
import type { QuotaAgent, QuotaWindow, WindowAlert } from "../quotaAlerts.ts";
import { isStale, type AgentUsages } from "../usage.ts";

export const QUOTA_RESET_SUBS_KEY = "fuyu-quota-reset-subs";
export const QUOTA_RESET_SUBS_EVENT = "fuyu-quota-reset-subs-changed";

const VALID_AGENTS: readonly QuotaAgent[] = ["claude", "codex", "antigravity"];
const HIDDEN_AGENT_ID: Record<QuotaAgent, string> = {
  claude: "claudeCode",
  codex: "codex",
  antigravity: "antigravity",
};
const MAX_OVERDUE_MS = 24 * 3_600_000;
const DUE_GRACE_MS = 15_000;
const EARLY_RESET_MIN_PREV_USED = 20;
const EARLY_RESET_MAX_NEXT_USED = 5;
const EARLY_RESET_MIN_REMAINING_MS = 30 * 60_000;
const EARLY_RESET_ADVANCE_MS = 60_000;
const EARLY_RESET_CONFIRM_MS = 60_000;

export type QuotaWindowSub = {
  agent: QuotaAgent;
  window: QuotaWindow;
  resetsAt: number;
  createdAt: number;
};

export type SubscribableWindow = {
  agent: QuotaAgent;
  window: QuotaWindow;
  used: number;
  resetsAt: number;
};

export type ResetConfirmStatus = "confirmed" | "estimated";

export type EarlyResetState = {
  prev: Map<string, { used: number; resetsAt: number | null; at: number }>;
  pending: Map<string, { detectedAt: number; prevResetsAt: number; used: number; resetsAt: number | null }>;
};

export function emptyEarlyResetState(): EarlyResetState {
  return { prev: new Map(), pending: new Map() };
}

export function windowSubKey(agent: QuotaAgent, window: QuotaWindow): string {
  return `${agent}:${window}`;
}

export function normalizeWindowSubs(value: unknown): QuotaWindowSub[] {
  if (!Array.isArray(value)) return [];
  const seen = new Set<string>();
  const out: QuotaWindowSub[] = [];
  for (const item of value) {
    if (!item || typeof item !== "object") continue;
    const raw = item as Record<string, unknown>;
    const agent = raw.agent;
    if (typeof agent !== "string" || !(VALID_AGENTS as readonly string[]).includes(agent)) continue;
    const window = typeof raw.window === "string" ? raw.window.trim() : "";
    const resetsAt = typeof raw.resetsAt === "number" && Number.isFinite(raw.resetsAt) && raw.resetsAt > 0 ? raw.resetsAt : null;
    if (!window || resetsAt === null) continue;
    const key = windowSubKey(agent as QuotaAgent, window);
    if (seen.has(key)) continue;
    seen.add(key);
    const createdAt = typeof raw.createdAt === "number" && Number.isFinite(raw.createdAt) ? raw.createdAt : resetsAt;
    out.push({ agent: agent as QuotaAgent, window, resetsAt, createdAt });
  }
  return out.sort((a, b) => a.resetsAt - b.resetsAt);
}

export function loadWindowSubs(): QuotaWindowSub[] {
  return normalizeWindowSubs(readJson(QUOTA_RESET_SUBS_KEY));
}

export function saveWindowSubs(subs: readonly QuotaWindowSub[]) {
  writeJson(QUOTA_RESET_SUBS_KEY, normalizeWindowSubs(subs));
}

export function hasWindowSub(subs: readonly QuotaWindowSub[], agent: QuotaAgent, window: QuotaWindow): boolean {
  return subs.some((item) => item.agent === agent && item.window === window);
}

export function toggleWindowSub(
  subs: readonly QuotaWindowSub[],
  target: { agent: QuotaAgent; window: QuotaWindow; resetsAt: number },
  now = Date.now(),
): QuotaWindowSub[] {
  const key = windowSubKey(target.agent, target.window);
  if (subs.some((item) => windowSubKey(item.agent, item.window) === key)) {
    return subs.filter((item) => windowSubKey(item.agent, item.window) !== key);
  }
  return normalizeWindowSubs([...subs, { agent: target.agent, window: target.window, resetsAt: target.resetsAt, createdAt: now }]);
}

export function pruneWindowSubs(subs: readonly QuotaWindowSub[], now: number, maxOverdueMs = MAX_OVERDUE_MS): QuotaWindowSub[] {
  return subs.filter((item) => now - item.resetsAt <= maxOverdueMs);
}

function readAgentUsage(usages: AgentUsages, agent: QuotaAgent): AgentUsage | null {
  if (agent === "claude") return usages.claude;
  if (agent === "codex") return usages.codex;
  return usages.others?.antigravity ?? null;
}

function windowEntries(usage: AgentUsage): [QuotaWindow, UsageWindow][] {
  const entries: [QuotaWindow, UsageWindow][] = [];
  if (usage.fiveHour) entries.push(["fiveHour", usage.fiveHour]);
  if (usage.sevenDay) entries.push(["sevenDay", usage.sevenDay]);
  for (const model of usage.models ?? []) {
    if (model.name) entries.push([model.name, model]);
  }
  return entries;
}

export function subscribableWindows(
  usages: AgentUsages | undefined,
  hiddenProviders: readonly string[] = [],
  now = usages?.readAt ?? Date.now(),
): SubscribableWindow[] {
  if (!usages) return [];
  const out: SubscribableWindow[] = [];
  for (const agent of VALID_AGENTS) {
    if (hiddenProviders.includes(HIDDEN_AGENT_ID[agent])) continue;
    const usage = readAgentUsage(usages, agent);
    if (!usage) continue;
    for (const [window, limit] of windowEntries(usage)) {
      if (limit.resetsAt !== null && limit.resetsAt > now) {
        out.push({ agent, window, used: limit.used, resetsAt: limit.resetsAt });
      }
    }
  }
  return out;
}

export function takeDueWindowSubs(
  subs: readonly QuotaWindowSub[],
  now: number,
  graceMs = DUE_GRACE_MS,
): { due: QuotaWindowSub[]; remaining: QuotaWindowSub[] } {
  const due: QuotaWindowSub[] = [];
  const remaining: QuotaWindowSub[] = [];
  for (const sub of pruneWindowSubs(subs, now)) {
    if (now >= sub.resetsAt + graceMs) {
      due.push(sub);
    } else {
      remaining.push(sub);
    }
  }
  return { due, remaining };
}

export function confirmWindowReset(sub: QuotaWindowSub, usage: AgentUsage | null, now: number): ResetConfirmStatus {
  if (!usage || usage.updatedAt === null || usage.updatedAt < sub.resetsAt || isStale(usage, now)) {
    return "estimated";
  }
  const match = windowEntries(usage).find(([window]) => window === sub.window)?.[1];
  if (!match) return "confirmed";
  if (match.used <= EARLY_RESET_MAX_NEXT_USED) return "confirmed";
  if (match.resetsAt !== null && match.resetsAt > sub.resetsAt + EARLY_RESET_ADVANCE_MS) return "confirmed";
  return "estimated";
}

export function detectEarlyResets(
  state: EarlyResetState,
  usages: AgentUsages,
  now: number,
  confirmDelayMs = EARLY_RESET_CONFIRM_MS,
): WindowAlert[] {
  const alerts: WindowAlert[] = [];
  for (const agent of VALID_AGENTS) {
    const usage = readAgentUsage(usages, agent);
    if (!usage || isStale(usage, now)) continue;
    for (const [window, limit] of windowEntries(usage)) {
      const key = windowSubKey(agent, window);
      const pending = state.pending.get(key);
      if (pending) {
        if (limit.used > EARLY_RESET_MAX_NEXT_USED) {
          state.pending.delete(key);
        } else if (now - pending.detectedAt >= confirmDelayMs) {
          state.pending.delete(key);
          alerts.push({ kind: "reset", agent, window, used: limit.used, resetsAt: limit.resetsAt });
        }
        state.prev.set(key, { used: limit.used, resetsAt: limit.resetsAt, at: now });
        continue;
      }
      const prev = state.prev.get(key);
      if (
        prev &&
        prev.used >= EARLY_RESET_MIN_PREV_USED &&
        prev.resetsAt !== null &&
        prev.resetsAt - now > EARLY_RESET_MIN_REMAINING_MS &&
        limit.used <= EARLY_RESET_MAX_NEXT_USED &&
        (limit.resetsAt === null || limit.resetsAt > prev.resetsAt + EARLY_RESET_ADVANCE_MS)
      ) {
        state.pending.set(key, {
          detectedAt: now,
          prevResetsAt: prev.resetsAt,
          used: limit.used,
          resetsAt: limit.resetsAt,
        });
      }
      state.prev.set(key, { used: limit.used, resetsAt: limit.resetsAt, at: now });
    }
  }
  return alerts;
}
