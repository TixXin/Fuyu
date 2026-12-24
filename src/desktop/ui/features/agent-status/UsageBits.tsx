import type { HoverCardLine } from "../../components/IslandHoverCard";
import { MiniRing } from "../../components/MiniRing";
import { useTranslation, type Translations } from "../../i18n";
import { AgentProviderIcon } from "./AgentProviderIcon";
import type { AgentUsageItem, AgentUsageShow, AgentUsageSource, AgentUsageStyle } from "./agentSettings";
import type { AgentUsage } from "./api";
import { formatUsd } from "./quotaAlerts";
import { balanceView } from "../../lib/agent-usage/balance";
import { BalanceSettingsLink } from "./credits/BalanceSettingsLink";
import { CreditsLink } from "./credits/CreditsLink";
import { creditEditions, formatCredit, shownUsagePercent, tightestWindow, untilReset, usageLevel, usageSourceLines, usageWindows, USAGE_SOURCE_ICONS, USAGE_SOURCE_LABELS, type CreditFigures, type UsageLine, type UsageWindowCell } from "./usage";

export const LEVEL_COLOR = { low: "var(--mint-text, var(--color-agent-idle))", medium: "var(--color-agent-waiting)", high: "var(--color-warning)" } as const;

const CURRENCY: Record<string, string> = { CNY: "¥", RMB: "¥", USD: "$" };

export type UsageToggle = (item: AgentUsageItem) => void;

export function money(currency: string, total: string): string {
  const symbol = CURRENCY[currency.toUpperCase()];
  return symbol ? `${symbol}${total}` : `${total} ${currency}`;
}

export function creditParts(credit: CreditFigures, text: Translations["agent"]["usage"], show: AgentUsageShow = "used") {
  if (credit.kind === "balance") {
    const value = money(credit.currency, credit.total);
    return { value, unit: text.balanceUnit, detail: "", full: text.balance(value) };
  }
  const today = formatCredit(credit.today);
  const value = formatCredit(credit.sevenDay);
  const full = text.credits(today, value);
  if (show !== "remaining") return { value, unit: text.creditsUnit, detail: text.creditsToday(today), full };
  const left = credit.balance ? balanceView(credit.balance, text.available) : null;
  if (!left) return { value, unit: text.creditsUnit, detail: text.noBalance, full: `${full} · ${text.noBalance}` };
  if (left.value === null) return { value, unit: text.creditsUnit, detail: left.brief, full: `${left.full} · ${full}` };
  const edition = creditEditions(credit).length > 1 ? text.available.edition : "";
  const joined = (...parts: string[]) => parts.filter(Boolean).join(" · ");
  return { value: left.value, unit: left.unit, detail: joined(edition, left.brief), full: joined(edition, left.full) };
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
  const cellsOf = useWindowCells();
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
      const left = balance ? balanceView(balance, available).full : "";
      const balanceLines = balance ? [{ text: named ? `${available.edition} · ${left}` : left, wrap: true }, { text: available.via, muted: true, wrap: true }] : [];
      const settingsLine = balance ? [{ text: available.openSettings, content: <BalanceSettingsLink /> }] : [];
      const links = editions.map((edition) => ({
        text: named ? t.agent.usage.viewCreditsOf[edition] : t.agent.usage.viewCredits,
        content: <CreditsLink edition={edition} inCard named={named} />,
      }));
      return [{ text: name }, { text: creditParts(line.credit, t.agent.usage).full, muted: true }, ...planLine, ...balanceLines, ...settingsLine, ...hintLine, ...links];
    }
    const rows = cellsOf(line.usage).map((cell) => {
      const reset = untilReset(cell.window.resetsAt, now);
      return { text: `${cell.label} ${usagePercentLabel(cell.window.used, show, t.agent.usage)}${reset ? ` · ${t.agent.usage.resetsIn(reset)}` : ""}`, color: LEVEL_COLOR[usageLevel(cell.window.used)] };
    });
    const cost = line.cost ? [{ text: t.agent.usage.cost({ fiveHour: formatUsd(line.cost.fiveHour), today: formatUsd(line.cost.today), week: formatUsd(line.cost.week) }), muted: true, wrap: true }] : [];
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
