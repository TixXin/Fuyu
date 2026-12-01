import type { Translations } from "../../i18n";
import type { AgentCost, AgentUsage } from "./api";
import { isStale, type AgentUsages } from "./usage.ts";

export type QuotaAgent = "claude" | "codex";
export type QuotaWindow = "fiveHour" | "sevenDay";

export type BudgetPeriod = "day" | "week";
export type Budgets = Record<BudgetPeriod, number>;

export type WindowAlert = { kind: "low" | "reset"; agent: QuotaAgent; window: QuotaWindow; used: number; resetsAt: number | null };
export type BudgetAlert = { kind: "budget"; period: BudgetPeriod; spent: number; budget: number };
export type QuotaAlert = WindowAlert | BudgetAlert;

export type QuotaState = { seen: Set<string>; reached: Set<string>; budgeted: Set<string> };

export function emptyQuotaState(): QuotaState {
  return { seen: new Set(), reached: new Set(), budgeted: new Set() };
}

const RESET_DROP = 30;

const WINDOWS: QuotaWindow[] = ["fiveHour", "sevenDay"];

export function takeQuotaAlerts(state: QuotaState, usages: AgentUsages, percent: number, now: number): WindowAlert[] {
  if (percent <= 0) return [];
  const alerts: WindowAlert[] = [];
  const read: [QuotaAgent, AgentUsage | null][] = [["claude", usages.claude], ["codex", usages.codex]];
  for (const [agent, usage] of read) {
    if (!usage || isStale(usage, now)) continue;
    for (const window of WINDOWS) {
      const limit = usage[window];
      if (!limit) continue;
      const key = `${agent}:${window}`;
      const base = { agent, window, used: limit.used, resetsAt: limit.resetsAt };
      const firstLook = !state.seen.has(key);
      state.seen.add(key);
      if (!state.reached.has(key) && limit.used >= percent) {
        state.reached.add(key);
        if (!firstLook) alerts.push({ kind: "low", ...base });
      } else if (state.reached.has(key) && limit.used <= Math.max(0, percent - RESET_DROP)) {
        state.reached.delete(key);
        alerts.push({ kind: "reset", ...base });
      }
    }
  }
  return alerts;
}

export function spentIn(cost: AgentCost, period: BudgetPeriod): number {
  return period === "day" ? cost.claude.today + cost.codex.today : cost.claude.week + cost.codex.week;
}

export function takeBudgetAlerts(state: QuotaState, cost: AgentCost | null | undefined, budgets: Budgets, canShow = true): BudgetAlert[] {
  if (!cost || !canShow) return [];
  const alerts: BudgetAlert[] = [];
  for (const period of ["day", "week"] as const) {
    const budget = budgets[period];
    const spent = spentIn(cost, period);
    if (budget <= 0 || spent < budget) continue;
    const key = `${period}:${period === "day" ? cost.dayStart : cost.weekStart}:${budget}`;
    if (state.budgeted.has(key)) continue;
    state.budgeted.add(key);
    alerts.push({ kind: "budget", period, spent, budget });
  }
  return alerts;
}

export function formatUsd(value: number): string {
  return `$${value.toFixed(value >= 100 ? 0 : 2)}`;
}

export function quotaAlertText(alert: QuotaAlert, text: Translations["agent"]["quota"]): { label: string; short: string } {
  if (alert.kind === "budget") {
    const spent = formatUsd(alert.spent);
    return { label: text.budget(text[alert.period], spent, formatUsd(alert.budget)), short: spent };
  }
  const agent = alert.agent === "claude" ? "Claude" : "Codex";
  const span = alert.window === "fiveHour" ? text.fiveHour : text.sevenDay;
  if (alert.kind === "low") return { label: text.low(agent, span, Math.round(alert.used)), short: `${Math.round(alert.used)}%` };
  return { label: text.reset(agent, span), short: span };
}
