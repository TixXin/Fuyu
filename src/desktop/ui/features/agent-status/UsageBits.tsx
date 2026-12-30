import { useContext } from "react";
import type { HoverCardLine } from "../../components/IslandHoverCard";
import { MiniRing } from "../../components/MiniRing";
import { useTranslation, type Translations } from "../../i18n";
import { AgentProviderIcon } from "./AgentProviderIcon";
import type { AgentUsageItem, AgentUsageShow, AgentUsageSource, AgentUsageStyle } from "./agentSettings";
import type { AgentUsage } from "./api";
import { formatUsd } from "./quotaAlerts";
import { groupPeaks, usageRows } from "../../lib/agent-usage/groups";
import { balanceLines, balanceView } from "../../lib/agent-usage/balance";
import { BalanceSettingsLink } from "./credits/BalanceSettingsLink";
import { CreditsLink } from "./credits/CreditsLink";
import { WorkbuddyRefreshButton, WorkbuddyRefreshContext } from "./credits/WorkbuddyRefresh";
import { creditEditions, formatCredit, shownUsagePercent, tightestWindow, untilReset, usageLevel, usageSourceLines, usageWindows, USAGE_SOURCE_ICONS, USAGE_SOURCE_LABELS, type CreditFigures, type UsageLine, type UsageWindowCell } from "./usage";

export const LEVEL_COLOR = { low: "var(--mint-text, var(--color-agent-idle))", medium: "var(--color-agent-waiting)", high: "var(--color-warning)" } as const;

const UNKNOWN = "—";
const CURRENCY: Record<string, string> = { CNY: "¥", RMB: "¥", USD: "$" };

export type UsageToggle = (item: AgentUsageItem) => void;

export function money(currency: string, total: string): string {
  const symbol = CURRENCY[currency.toUpperCase()];
  return symbol ? `${symbol}${total}` : `${total} ${currency}`;
}

export function creditParts(credit: CreditFigures, text: Translations["agent"]["usage"], show: AgentUsageShow = "used") {
  if (credit.kind === "balance") {
    const value = money(credit.currency, credit.total);
    return { value, unit: text.balanceUnit, beside: "", detail: "", full: text.balance(value) };
  }
  const today = formatCredit(credit.today);
  const value = formatCredit(credit.sevenDay);
  const full = text.credits(today, value);
  const left = credit.balance ? balanceView(credit.balance, text.available) : null;
  const joined = (...parts: string[]) => parts.filter(Boolean).join(" · ");
  const edition = creditEditions(credit).length > 1 ? text.available.edition : "";
  if (show !== "remaining") {
    const beside = left ? text.available.leftShort(left.value ?? UNKNOWN) : "";
    const about = left ? joined(edition, left.value !== null && credit.balance?.state === "ready" ? "" : left.brief) : "";
    return { value, unit: text.creditsUnit, beside, detail: joined(beside, about, text.creditsToday(today)), full: joined(full, beside, about) };
  }
  if (!left || left.value === null) {
    const beside = left?.brief ?? text.noBalance;
    return { value: UNKNOWN, unit: text.available.unit, beside, detail: joined(beside, text.available.usedWeek(value)), full: left ? `${left.full} · ${full}` : `${full} · ${text.noBalance}` };
  }
  const week = left.used === null ? text.available.usedWeek(value) : "";
  const beside = left.used ?? week;
  return { value: left.value, unit: left.unit, beside, detail: joined(beside, edition, left.brief), full: joined(edition, left.full, week) };
}

export function CreditUnit({ parts, className }: { parts: ReturnType<typeof creditParts>; className: string }) {
  return (
    <>
      {parts.unit && <span className={className}>{parts.unit}</span>}
      {parts.beside && <span className={className}>{`· ${parts.beside}`}</span>}
    </>
  );
}

export function InlineCreditsLink({ credit, show }: { credit: CreditFigures; show?: AgentUsageShow }) {
  const [edition] = creditEditions(credit);
  const known = credit.kind === "credits" && credit.balance && (credit.balance.unlimited || credit.balance.remaining !== null);
  return edition && show === "remaining" && !known ? <CreditsLink edition={edition} /> : null;
}

export function useWindowCells() {
  const text = useTranslation().agent.usage;
  return (usage: AgentUsage): UsageWindowCell[] => usageWindows(usage, { fiveHour: text.fiveHour, sevenDay: text.sevenDay, names: text.windowNames });
}

export function briefCells(cells: readonly UsageWindowCell[], usage: AgentUsage): readonly UsageWindowCell[] {
  const peaks = groupPeaks(usage);
  return peaks.length > 1 ? cells.filter((cell) => peaks.includes(cell.window)) : cells.slice(0, 2);
}

export function peakCell(cells: readonly UsageWindowCell[], usage: AgentUsage): UsageWindowCell | null {
  const peak = tightestWindow(usage);
  return cells.find((cell) => cell.window === peak) ?? cells[0] ?? null;
}

export function usagePercentLabel(used: number, show: AgentUsageShow | undefined, text: Translations["agent"]["usage"]): string {
  const percent = Math.round(shownUsagePercent(used, show));
  return show === "remaining" ? text.remainingPercent(percent) : `${percent}%`;
}

export function useLineHover(show: AgentUsageShow = "used") {
  const t = useTranslation();
  const refreshCtx = useContext(WorkbuddyRefreshContext);
  return (line: UsageLine, now: number): HoverCardLine[] => {
    const name = USAGE_SOURCE_LABELS[line.source];
    if (!line.usage) {
      const balance = line.credit.kind === "credits" ? line.credit.balance : undefined;
      const plan = line.credit.kind === "credits" ? line.credit.plan ?? balance?.plan : null;
      const planLine = plan ? [{ text: t.claudeUsage.workbuddyPlan(t.claudeUsage.workbuddyPlans[plan] ?? plan), muted: true }] : [];
      const hintLine = line.credit.kind === "credits" && !balance ? [{ text: t.claudeUsage.workbuddyQuotaHint, muted: true }] : [];
      const editions = creditEditions(line.credit);
      const named = editions.length > 1;
      const available = t.agent.usage.available;
      const leftLines = balance
        ? [...balanceLines(balance, available, (label) => (named ? `${available.edition} · ${label}` : label)), { text: available.via, muted: true, wrap: true }]
        : [];
      const usedLines = line.credit.kind === "balance"
        ? [{ text: t.agent.usage.balanceTitle, value: creditParts(line.credit, t.agent.usage).value }]
        : [
            { text: t.agent.usage.creditsTitle, heading: true },
            { text: t.agent.usage.sevenDay, value: formatCredit(line.credit.sevenDay) },
            { text: t.agent.usage.today, value: formatCredit(line.credit.today) },
          ];
      const refreshLine = line.source === "workbuddy" && refreshCtx ? [{ text: t.common.refresh, content: <WorkbuddyRefreshButton variant="card" /> }] : [];
      const settingsLine = balance ? [{ text: available.openSettings, content: <BalanceSettingsLink /> }] : [];
      const links = editions.map((edition) => ({
        text: named ? t.agent.usage.viewCreditsOf[edition] : t.agent.usage.viewCredits,
        content: <CreditsLink edition={edition} inCard named={named} />,
      }));
      return [{ text: name }, ...planLine, ...leftLines, ...usedLines, ...refreshLine, ...settingsLine, ...hintLine, ...links];
    }
    const text = t.agent.usage;
    const rows = usageRows(line.usage, {
      spans: { fiveHour: text.fiveHour, sevenDay: text.sevenDay },
      names: text.windowNames,
      value: (window) => usagePercentLabel(window.used, show, text),
      reset: (window) => {
        const reset = untilReset(window.resetsAt, now);
        return reset && text.resetsIn(reset);
      },
      color: (window) => LEVEL_COLOR[usageLevel(window.used)],
    });
    const cost = line.cost
      ? [
          { text: text.costTitle, heading: true },
          { text: text.thisWeek, value: formatUsd(line.cost.week) },
          { text: text.today, value: formatUsd(line.cost.today) },
          { text: text.fiveHour, value: formatUsd(line.cost.fiveHour) },
        ]
      : [];
    return [{ text: name }, ...rows, ...cost, ...usageSourceLines(line.usage, now, t.claudeUsage).map((entry) => ({ ...entry, muted: true }))];
  };
}

export function SourceIcon({ source, size = 14, onToggle }: { source: AgentUsageSource; size?: number; onToggle?: UsageToggle }) {
  const t = useTranslation();
  const icon = <AgentProviderIcon provider={USAGE_SOURCE_ICONS[source]} size={size} />;
  if (!onToggle) return icon;
  const label = t.agent.usage.hide(USAGE_SOURCE_LABELS[source]);
  return (
    <button type="button" className="agent-usage__source" title={label} aria-label={label} onClick={(event) => { event.stopPropagation(); onToggle(source); }}>
      {icon}
    </button>
  );
}

export function UsageMeter({ used, style, size = 14, show = "used" }: { used: number; style: AgentUsageStyle; size?: number; show?: AgentUsageShow }) {
  const level = usageLevel(used);
  const value = shownUsagePercent(used, show);
  if (style === "ring") return <MiniRing rings={[{ value: value / 100, color: LEVEL_COLOR[level] }]} size={size} strokeWidth={Math.max(2.2, size / 6)} ariaLabel={`${Math.round(value)}%`} />;
  if (style === "bar") {
    return (
      <span className="agent-usage__bar" aria-hidden="true">
        <span style={{ width: `${value}%`, background: LEVEL_COLOR[level] }} />
      </span>
    );
  }
  return null;
}

export function UsageValue({ used, show = "used" }: { used: number; show?: AgentUsageShow }) {
  return <strong className={`agent-usage__value agent-usage__value--${usageLevel(used)}`}>{Math.round(shownUsagePercent(used, show))}%</strong>;
}
