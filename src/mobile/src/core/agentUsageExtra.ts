export type UsageWallet = {
  currency: string;
  total: string;
  toppedUp?: string;
  granted?: string;
};

export type UsageCredits = {
  today: number;
  sevenDay: number;
  total: number;
  totalTokens: number;
  sessions: number;
};

export type UsageBalance = {
  available?: boolean;
  wallets?: UsageWallet[];
  credits?: UsageCredits;
};

export type SessionFailureReason = "quota" | "rateLimit" | "network" | "stopped" | "other";

export type UsageWindowLabelKey =
  | "usageWindowMonth"
  | "usageWindowThirdParty5h"
  | "usageWindowThirdParty7d"
  | "usageWindowCursorAuto"
  | "usageWindowCursorApi"
  | "usageWindowMcpMonth";

export type SessionStopNotice =
  | {
      kind: "quota";
      provider: string;
      resetsAt: number | null;
      balanceDepleted: boolean;
      fromReason: boolean;
    }
  | {
      kind: "rateLimit";
      provider: string;
      resetsAt: number | null;
      fromReason: true;
    }
  | {
      kind: "network";
      provider: string;
      resetsAt: null;
      fromReason: true;
    }
  | {
      kind: "stopped";
      provider: string;
      resetsAt: null;
      fromReason: true;
    };

const FAILURE_REASON_SET = new Set<SessionFailureReason>(["quota", "rateLimit", "network", "stopped", "other"]);

const WINDOW_LABELS: Record<string, UsageWindowLabelKey> = {
  month: "usageWindowMonth",
  "3p5h": "usageWindowThirdParty5h",
  "3p7d": "usageWindowThirdParty7d",
  cursorauto: "usageWindowCursorAuto",
  cursorapi: "usageWindowCursorApi",
  mcpmonth: "usageWindowMcpMonth",
};

const isRecord = (value: unknown): value is Record<string, unknown> =>
  typeof value === "object" && value !== null && !Array.isArray(value);

function finiteNonNegative(value: unknown): number | null {
  return typeof value === "number" && Number.isFinite(value) && value >= 0 ? value : null;
}

function cleanText(value: unknown, maxLen: number): string | undefined {
  if (typeof value !== "string") return undefined;
  const trimmed = value.trim();
  return trimmed ? trimmed.slice(0, maxLen) : undefined;
}

export function cleanUsageBalance(raw: unknown): UsageBalance | undefined {
  if (!isRecord(raw)) return undefined;
  const wallets: UsageWallet[] = [];
  if (Array.isArray(raw.wallets)) {
    for (const item of raw.wallets) {
      if (!isRecord(item)) continue;
      const currency = cleanText(item.currency, 16);
      const total = cleanText(item.total, 32);
      if (!currency || !total) continue;
      const toppedUp = cleanText(item.toppedUp, 32);
      const granted = cleanText(item.granted, 32);
      wallets.push({
        currency,
        total,
        ...(toppedUp ? { toppedUp } : {}),
        ...(granted ? { granted } : {}),
      });
    }
  }
  let credits: UsageCredits | undefined;
  if (isRecord(raw.credits)) {
    const today = finiteNonNegative(raw.credits.today);
    const sevenDay = finiteNonNegative(raw.credits.sevenDay);
    const total = finiteNonNegative(raw.credits.total);
    if (today !== null && sevenDay !== null && total !== null) {
      credits = {
        today: Math.round(today * 100) / 100,
        sevenDay: Math.round(sevenDay * 100) / 100,
        total: Math.round(total * 100) / 100,
        totalTokens: Math.round(finiteNonNegative(raw.credits.totalTokens) ?? 0),
        sessions: Math.round(finiteNonNegative(raw.credits.sessions) ?? 0),
      };
    }
  }
  if (wallets.length === 0 && !credits) return undefined;
  return {
    ...(typeof raw.available === "boolean" ? { available: raw.available } : {}),
    ...(wallets.length > 0 ? { wallets } : {}),
    ...(credits ? { credits } : {}),
  };
}

export function parseFailureReason(raw: unknown): SessionFailureReason | null {
  if (typeof raw !== "string") return null;
  const trimmed = raw.trim() as SessionFailureReason;
  return FAILURE_REASON_SET.has(trimmed) ? trimmed : null;
}

export function isBalanceDepleted(item: { balance?: UsageBalance } | null | undefined): boolean {
  const balance = item?.balance;
  if (!balance) return false;
  if (balance.available === false) return true;
  if (balance.available === true) return false;
  const wallets = balance.wallets ?? [];
  if (wallets.length === 0) return false;
  return wallets.every((wallet) => {
    const value = Number(wallet.total);
    return Number.isFinite(value) && value <= 0;
  });
}

export function formatWalletAmount(currency: string, total: string): string {
  const clean = total.trim();
  const upper = currency.trim().toUpperCase();
  if (upper === "CNY" || upper === "RMB") return `¥${clean}`;
  if (upper === "USD") return `$${clean}`;
  return `${upper} ${clean}`;
}

export function formatCreditNumber(value: number): string {
  if (!Number.isFinite(value)) return "0";
  const rounded = Math.round(value * 100) / 100;
  return Number.isInteger(rounded) ? String(rounded) : rounded.toFixed(2).replace(/0$/, "");
}

export function windowLabelKey(name: string): UsageWindowLabelKey | null {
  const normalized = name.trim().toLowerCase();
  return WINDOW_LABELS[normalized] ?? null;
}

export function shouldShowHeaderQuotaBadge(badge: unknown, notice: SessionStopNotice | null | undefined): boolean {
  if (!badge) return false;
  return !notice;
}
