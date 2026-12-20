import type { AgentUsageShow, AgentUsageSource } from "./agentSettings.ts";
import type { UsageWindow } from "./api";
import {
  availableLines,
  formatCredit,
  isStale,
  shownUsagePercent,
  usageWindows,
  type AgentUsages,
  type CreditSource,
  type UsageLine,
  type UsageView,
} from "./usage.ts";

export type QuotaTone = "ok" | "warn" | "danger";

export type OverviewRing = {
  key: string;
  label: string;
  used: number;
  display: number;
  ratio: number;
  tone: QuotaTone;
  resetsAt: number | null;
};

export type OverviewCard =
  | { kind: "single"; source: AgentUsageSource; stale: boolean; ring: OverviewRing; line: UsageLine }
  | { kind: "concentric"; source: AgentUsageSource; stale: boolean; outer: OverviewRing; inner: OverviewRing; center: OverviewRing; line: UsageLine }
  | { kind: "dual"; source: AgentUsageSource; stale: boolean; rings: [OverviewRing, OverviewRing]; line: UsageLine }
  | { kind: "balance"; source: CreditSource; total: string; currency: string; line: UsageLine }
  | { kind: "credits"; source: CreditSource; sevenDay: string; today: string; plan: string | null; line: UsageLine };

export type OverviewLabels = {
  fiveHour: string;
  weekly: string;
  monthly: string;
  gemini: string;
  thirdParty: string;
  names?: Readonly<Record<string, string>>;
};

export function quotaTone(used: number): QuotaTone {
  const clamped = Math.max(0, Math.min(100, Number.isFinite(used) ? used : 0));
  const remaining = 100 - clamped;
  if (remaining <= 10) return "danger";
  if (remaining <= 30) return "warn";
  return "ok";
}

function toRing(key: string, label: string, window: UsageWindow, show: AgentUsageShow): OverviewRing {
  const shown = shownUsagePercent(window.used, show);
  return {
    key,
    label,
    used: window.used,
    display: Math.round(shown),
    ratio: shown > 0 ? Math.max(0.035, shown / 100) : 0,
    tone: quotaTone(window.used),
    resetsAt: window.resetsAt,
  };
}

function tightestOf(windows: readonly UsageWindow[]): UsageWindow {
  return windows.reduce((tightest, window) => (window.used > tightest.used ? window : tightest), windows[0]);
}

function periodLabel(key: string, window: UsageWindow, fallback: string, labels: OverviewLabels): string {
  if (key === "sevenDay") return labels.weekly;
  if (key === "fiveHour") return labels.fiveHour;
  if (window.name === "month") return labels.monthly;
  return fallback;
}

export function buildOverviewCards(
  usages: AgentUsages,
  view: Pick<UsageView, "agentsOff" | "show">,
  labels: OverviewLabels,
): OverviewCard[] {
  const show = view.show ?? "used";
  const cards: OverviewCard[] = [];

  for (const line of availableLines(usages, view.agentsOff)) {
    if (!line.usage) {
      if (line.credit.kind === "balance") {
        cards.push({
          kind: "balance",
          source: line.source,
          total: line.credit.total,
          currency: line.credit.currency,
          line,
        });
      } else {
        cards.push({
          kind: "credits",
          source: line.source,
          sevenDay: formatCredit(line.credit.sevenDay),
          today: formatCredit(line.credit.today),
          plan: line.credit.plan ?? null,
          line,
        });
      }
      continue;
    }

    const usage = line.usage;
    const stale = isStale(usage, usages.readAt);

    if (line.source === "antigravity") {
      const gemini = [
        usage.fiveHour,
        usage.sevenDay,
        ...usage.models.filter((window) => /gemini/i.test(window.name)),
      ].filter((window): window is UsageWindow => window !== null);
      const thirdParty = usage.models.filter((window) => /^(3p|claude|gpt)/i.test(window.name));
      if (gemini.length > 0 && thirdParty.length > 0) {
        cards.push({
          kind: "dual",
          source: line.source,
          stale,
          rings: [
            toRing("gemini", labels.gemini, tightestOf(gemini), show),
            toRing("thirdParty", labels.thirdParty, tightestOf(thirdParty), show),
          ],
          line,
        });
        continue;
      }
    }

    if (usage.fiveHour && usage.sevenDay) {
      const outer = toRing("sevenDay", labels.weekly, usage.sevenDay, show);
      const inner = toRing("fiveHour", labels.fiveHour, usage.fiveHour, show);
      const center = inner.used >= outer.used ? inner : outer;
      cards.push({ kind: "concentric", source: line.source, stale, outer, inner, center, line });
      continue;
    }

    const cells = usageWindows(usage, {
      fiveHour: labels.fiveHour,
      sevenDay: labels.weekly,
      names: labels.names,
    });
    if (cells.length === 0) continue;

    if (cells.length === 1) {
      const cell = cells[0];
      cards.push({
        kind: "single",
        source: line.source,
        stale,
        ring: toRing(cell.key, periodLabel(cell.key, cell.window, cell.label, labels), cell.window, show),
        line,
      });
      continue;
    }

    if (usage.fiveHour && !usage.sevenDay) {
      const inner = toRing(cells[0].key, labels.fiveHour, cells[0].window, show);
      const outer = toRing(cells[1].key, periodLabel(cells[1].key, cells[1].window, cells[1].label, labels), cells[1].window, show);
      const center = inner.used >= outer.used ? inner : outer;
      cards.push({ kind: "concentric", source: line.source, stale, outer, inner, center, line });
      continue;
    }

    cards.push({
      kind: "dual",
      source: line.source,
      stale,
      rings: [
        toRing(cells[0].key, periodLabel(cells[0].key, cells[0].window, cells[0].label, labels), cells[0].window, show),
        toRing(cells[1].key, periodLabel(cells[1].key, cells[1].window, cells[1].label, labels), cells[1].window, show),
      ],
      line,
    });
  }

  return cards;
}
