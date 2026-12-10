import type { AgentCost, CostBreakdownItem } from "../../lib/agent-usage/types";

export type CostBreakdownTab = "overview" | "project" | "model";
export type CostBreakdownPeriod = "day" | "week";

export type RankedCostRow = {
  key: string;
  label: string;
  path: string | null;
  amount: number;
  share: number;
  isOther?: boolean;
  otherCount?: number;
};

export type RankedCostResult = {
  total: number;
  rows: RankedCostRow[];
};

export const DEFAULT_BREAKDOWN_LIMIT = 8;

function amountFor(item: Pick<CostBreakdownItem, "today" | "week">, period: CostBreakdownPeriod): number {
  const value = period === "day" ? item.today : item.week;
  return Number.isFinite(value) && value > 0 ? value : 0;
}

export function overviewCostRows(
  cost: AgentCost | null | undefined,
  period: CostBreakdownPeriod,
  labels: { claude: string; codex: string },
): RankedCostResult {
  if (!cost) return { total: 0, rows: [] };
  const raw = [
    { key: "claude", label: labels.claude, amount: amountFor(cost.claude, period) },
    { key: "codex", label: labels.codex, amount: amountFor(cost.codex, period) },
  ].filter((entry) => entry.amount > 0);
  raw.sort((a, b) => b.amount - a.amount || a.label.localeCompare(b.label));
  const total = raw.reduce((sum, entry) => sum + entry.amount, 0);
  return {
    total,
    rows: raw.map((entry) => ({
      key: entry.key,
      label: entry.label,
      path: null,
      amount: entry.amount,
      share: total > 0 ? entry.amount / total : 0,
    })),
  };
}

export function rankedCostRows(
  items: readonly CostBreakdownItem[] | undefined,
  period: CostBreakdownPeriod,
  options: { noProjectLabel: string; otherLabel: (count: number) => string; limit?: number },
): RankedCostResult {
  if (!items || items.length === 0) return { total: 0, rows: [] };
  const limit = Math.max(1, options.limit ?? DEFAULT_BREAKDOWN_LIMIT);
  const priced = items
    .map((item) => ({
      key: item.key,
      label: item.label.trim() || options.noProjectLabel,
      path: item.path ?? null,
      amount: amountFor(item, period),
    }))
    .filter((item) => item.amount > 0);
  priced.sort((a, b) => b.amount - a.amount || a.label.localeCompare(b.label) || a.key.localeCompare(b.key));
  const total = priced.reduce((sum, item) => sum + item.amount, 0);
  if (total <= 0) return { total: 0, rows: [] };

  const visible = priced.slice(0, limit);
  const rows: RankedCostRow[] = visible.map((item) => ({
    key: item.key || "__none__",
    label: item.label,
    path: item.path,
    amount: item.amount,
    share: item.amount / total,
  }));
  const rest = priced.slice(limit);
  if (rest.length > 0) {
    const amount = rest.reduce((sum, item) => sum + item.amount, 0);
    rows.push({
      key: "__other__",
      label: options.otherLabel(rest.length),
      path: null,
      amount,
      share: amount / total,
      isOther: true,
      otherCount: rest.length,
    });
  }
  return { total, rows };
}

export function formatShare(share: number): string {
  if (!Number.isFinite(share) || share <= 0) return "0%";
  if (share < 0.01) return "<1%";
  return `${Math.round(share * 100)}%`;
}
