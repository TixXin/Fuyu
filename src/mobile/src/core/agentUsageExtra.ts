export type UsageShowMode = "used" | "remaining";

export type DesktopUsagePrefs = {
  warnPercent: number;
  show: UsageShowMode;
  hidden: string[];
  codexOfficialUsage?: boolean;
};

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

export type UsageCreditsLeft = {
  remaining?: number;
  unlimited: boolean;
  updatedAt: number;
};

export type UsageBalance = {
  available?: boolean;
  wallets?: UsageWallet[];
  credits?: UsageCredits;
  creditsLeft?: UsageCreditsLeft;
};

export type SessionFailureReason = "quota" | "rateLimit" | "network" | "stopped" | "other";

export type UsageWindowLabelKey =
  | "usageWindowDay"
  | "usageWindowMonth"
  | "usageWindowGemini5h"
  | "usageWindowGemini7d"
  | "usageWindowThirdParty5h"
  | "usageWindowThirdParty7d"
  | "usageWindowCursorAuto"
  | "usageWindowCursorApi"
  | "usageWindowMcpMonth";

export type UsagePlanLabelKey =
  | "usagePlanFree"
  | "usagePlanProTrial"
  | "usagePlanPro"
  | "usagePlanYouth"
  | "usagePlanAdvanced"
  | "usagePlanFlagship"
  | "usagePlanBuddyOneVip"
  | "usagePlanUltimate"
  | "usagePlanExclusive"
  | "usagePlanEnterprise";

export type UsageErrorLabelKey =
  | "usageErrorTokenExpired"
  | "usageErrorLoginRequired"
  | "usageErrorForbidden"
  | "usageErrorRateLimited"
  | "usageErrorNetwork"
  | "usageErrorEndpointChanged"
  | "usageErrorGeneric";

export type UsageStaleReasonLabelKey =
  | "usageStaleHint"
  | "usageStaleCodexLocalOnly"
  | "usageStaleCodex"
  | "usageStaleHud"
  | "usageStaleStatusline";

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
  day: "usageWindowDay",
  month: "usageWindowMonth",
  gemini5h: "usageWindowGemini5h",
  gemini7d: "usageWindowGemini7d",
  "3p5h": "usageWindowThirdParty5h",
  "3p7d": "usageWindowThirdParty7d",
  cursorauto: "usageWindowCursorAuto",
  cursorapi: "usageWindowCursorApi",
  mcpmonth: "usageWindowMcpMonth",
};

const WORKBUDDY_PLAN_LABELS: Record<string, UsagePlanLabelKey> = {
  free: "usagePlanFree",
  pro_trial: "usagePlanProTrial",
  pro: "usagePlanPro",
  youth: "usagePlanYouth",
  advanced: "usagePlanAdvanced",
  flagship: "usagePlanFlagship",
  buddyonevip: "usagePlanBuddyOneVip",
  ultimate: "usagePlanUltimate",
  exclusive: "usagePlanExclusive",
  enterprise: "usagePlanEnterprise",
};

const USAGE_ERROR_LABELS: Record<string, UsageErrorLabelKey> = {
  tokenexpired: "usageErrorTokenExpired",
  loginrequired: "usageErrorLoginRequired",
  forbidden: "usageErrorForbidden",
  ratelimited: "usageErrorRateLimited",
  network: "usageErrorNetwork",
  noproxy: "usageErrorNetwork",
  endpointchanged: "usageErrorEndpointChanged",
};

const STALE_REASON_LABELS: Record<string, UsageStaleReasonLabelKey> = {
  codexlocalonly: "usageStaleCodexLocalOnly",
  codex: "usageStaleCodex",
  hud: "usageStaleHud",
  statusline: "usageStaleStatusline",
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

function cleanCreditsLeft(raw: unknown): UsageCreditsLeft | undefined {
  if (!isRecord(raw)) return undefined;
  const remaining = finiteNonNegative(raw.remaining);
  const updatedAt = finiteNonNegative(raw.updatedAt);
  const unlimited = raw.unlimited === true;
  if (updatedAt === null || (!unlimited && remaining === null)) return undefined;
  return { ...(remaining === null ? {} : { remaining: Math.round(remaining * 100) / 100 }), unlimited, updatedAt: Math.round(updatedAt) };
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
  const creditsLeft = credits && cleanCreditsLeft(raw.creditsLeft);
  return {
    ...(typeof raw.available === "boolean" ? { available: raw.available } : {}),
    ...(wallets.length > 0 ? { wallets } : {}),
    ...(credits ? { credits } : {}),
    ...(creditsLeft ? { creditsLeft } : {}),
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
  const trimmed = total.trim();
  const match = /^(-?\d+)\.(\d{3,})$/.exec(trimmed);
  const clean = match ? `${match[1]}.${match[2].slice(0, 2)}` : trimmed;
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

export function planLabelKey(provider: string, plan: string | undefined): UsagePlanLabelKey | null {
  if (!plan) return null;
  if (provider.trim().toLowerCase() !== "workbuddy") return null;
  return WORKBUDDY_PLAN_LABELS[plan.trim().toLowerCase()] ?? null;
}

export function usageErrorLabelKey(code: string | undefined): UsageErrorLabelKey | null {
  if (!code || !code.trim()) return null;
  return USAGE_ERROR_LABELS[code.trim().toLowerCase()] ?? "usageErrorGeneric";
}

export function staleReasonLabelKey(reason: string | undefined): UsageStaleReasonLabelKey {
  if (!reason || !reason.trim()) return "usageStaleHint";
  return STALE_REASON_LABELS[reason.trim().toLowerCase()] ?? "usageStaleHint";
}

export function shownUsagePercent(used: number, show: "used" | "remaining" = "used"): number {
  const clamped = Math.min(100, Math.max(0, Number.isFinite(used) ? used : 0));
  return show === "remaining" ? Math.max(0, Math.round((100 - clamped) * 10) / 10) : clamped;
}

export function cleanDesktopPrefs(
  raw: unknown,
  canonicalProvider: (provider: string) => string,
  defaultWarnPercent: number,
): DesktopUsagePrefs | undefined {
  if (!isRecord(raw)) return undefined;
  const warnRaw = typeof raw.warnPercent === "number" && Number.isFinite(raw.warnPercent) ? raw.warnPercent : null;
  const warnPercent = warnRaw !== null ? Math.min(99, Math.max(50, Math.round(warnRaw))) : defaultWarnPercent;
  const show: UsageShowMode = raw.show === "remaining" ? "remaining" : "used";
  const hidden: string[] = [];
  if (Array.isArray(raw.hidden)) {
    const seen = new Set<string>();
    for (const item of raw.hidden) {
      if (typeof item !== "string") continue;
      const canonical = canonicalProvider(item);
      if (canonical && !seen.has(canonical)) {
        seen.add(canonical);
        hidden.push(canonical);
      }
    }
  }
  return {
    warnPercent,
    show,
    hidden,
    ...(typeof raw.codexOfficialUsage === "boolean" ? { codexOfficialUsage: raw.codexOfficialUsage } : {}),
  };
}

export function shouldShowHeaderQuotaBadge(badge: unknown, notice: SessionStopNotice | null | undefined): boolean {
  if (!badge) return false;
  return !notice;
}
