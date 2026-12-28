import type { HoverCardLine } from "../../components/IslandHoverCard";
import type { WorkbuddyBalanceText } from "../../i18n/sections/workbuddyBalance";
import type { BalanceParts, HoverUsage, WorkbuddyBalance } from "./types";

export const BALANCE_SWITCH = "workbuddyBalance";

const PARTS: readonly (keyof BalanceParts)[] = ["base", "gift", "purchased", "reward"];

export function readsBalance(config: Readonly<Record<string, unknown>>): boolean {
  return (config[BALANCE_SWITCH] ?? true) === true;
}

export function mayHaveBalance(usage: HoverUsage | undefined): boolean {
  return usage?.editions?.includes("cn") === true;
}

function newerBalance(asked: WorkbuddyBalance | null, listed: WorkbuddyBalance | undefined): WorkbuddyBalance | undefined {
  if (!asked || !listed) return asked ?? listed;
  return (listed.updatedAt ?? 0) > (asked.updatedAt ?? Infinity) ? listed : asked;
}

export function withBalance(usage: HoverUsage, allowed: boolean, asked: WorkbuddyBalance | null = null): HoverUsage {
  const balance = allowed ? newerBalance(asked, usage.balance) : undefined;
  if (balance === usage.balance) return usage;
  const { balance: _dropped, ...rest } = usage;
  return balance ? { ...rest, balance } : rest;
}

export function formatCredit(value: number): string {
  const digits = Math.abs(value) >= 100 ? 0 : 2;
  return value.toLocaleString("en-US", { maximumFractionDigits: digits });
}

export function currencySymbol(currency: string): string {
  if (currency === "CNY") return "¥";
  if (currency === "USD") return "$";
  return `${currency} `;
}

function clock(at: number): string {
  const read = new Date(at);
  const time = { hour: "2-digit", minute: "2-digit" } as const;
  return read.toDateString() === new Date().toDateString() ? read.toLocaleTimeString([], time) : read.toLocaleString([], { month: "numeric", day: "numeric", ...time });
}

export type BalanceView = { value: string | null; unit: string; used: string | null; brief: string; full: string };

export function usedCredits(balance: WorkbuddyBalance): number | null {
  return balance.unlimited || balance.remaining === null ? null : balance.used;
}

export function balanceView(balance: WorkbuddyBalance, text: WorkbuddyBalanceText): BalanceView {
  const value = balance.unlimited ? text.unlimited : balance.remaining === null ? null : formatCredit(balance.remaining);
  if (value === null) return { value, unit: "", used: null, brief: text.brief[balance.state], full: text.missing[balance.state] };
  const spent = usedCredits(balance);
  const used = spent === null ? null : text.used(formatCredit(spent));
  const shown = PARTS.filter((part) => (balance.parts?.[part] ?? 0) > 0);
  const parts = shown.length > 1 ? shown.map((part) => text.parts[part](formatCredit(balance.parts?.[part] ?? 0))).join(" · ") : "";
  const old = balance.state === "ready" ? "" : [balance.updatedAt === null ? "" : text.readAt(clock(balance.updatedAt)), text.brief[balance.state]].filter(Boolean).join(" · ");
  return { value, unit: balance.unlimited ? "" : text.unit, used, brief: old || parts, full: [text.left(value), used, old, parts].filter(Boolean).join(" · ") };
}

export function balanceLines(balance: WorkbuddyBalance, text: WorkbuddyBalanceText, named: (label: string) => string): HoverCardLine[] {
  const left = balanceView(balance, text);
  if (left.value === null) return [{ text: named(left.full), wrap: true }];
  const spent = usedCredits(balance);
  return [
    { text: named(text.title), value: left.value },
    ...(spent === null || balance.total === null ? [] : [{ text: text.usedOf(formatCredit(balance.total)), value: formatCredit(spent) }]),
    ...(left.brief ? [{ text: left.brief, muted: true, wrap: true }] : []),
  ];
}

export function balanceShare(balance: WorkbuddyBalance): number | null {
  if (balance.unlimited || balance.remaining === null || balance.total === null || balance.total <= 0) return null;
  return Math.max(0, Math.min(1, balance.remaining / balance.total));
}
