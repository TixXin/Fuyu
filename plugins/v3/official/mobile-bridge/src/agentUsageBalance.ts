export interface PhoneUsagePrefs {
  warnPercent: number;
  show: "used" | "remaining";
  hidden?: string[];
  codexOfficialUsage?: boolean;
}

export interface PhoneUsageWallet {
  currency: string;
  total: string;
  toppedUp?: string;
  granted?: string;
}

export interface PhoneUsageCredits {
  today: number;
  sevenDay: number;
  total: number;
  totalTokens: number;
  sessions: number;
}

export interface PhoneUsageCreditsLeft {
  remaining?: number;
  unlimited: boolean;
  updatedAt: number;
}

export interface PhoneUsageBalance {
  available?: boolean;
  wallets?: PhoneUsageWallet[];
  credits?: PhoneUsageCredits;
  creditsLeft?: PhoneUsageCreditsLeft;
}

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

function cleanWallet(raw: unknown): PhoneUsageWallet | null {
  if (!isRecord(raw)) return null;
  const currency = cleanText(raw.currency, 16);
  const total = cleanText(raw.total, 32);
  if (!currency || !total) return null;
  const toppedUp = cleanText(raw.toppedUp, 32);
  const granted = cleanText(raw.granted, 32);
  return {
    currency,
    total,
    ...(toppedUp ? { toppedUp } : {}),
    ...(granted ? { granted } : {}),
  };
}

function cleanCredits(raw: unknown): PhoneUsageCredits | undefined {
  if (!isRecord(raw)) return undefined;
  const today = finiteNonNegative(raw.today);
  const sevenDay = finiteNonNegative(raw.sevenDay);
  const total = finiteNonNegative(raw.total);
  if (today === null || sevenDay === null || total === null) return undefined;
  const totalTokens = finiteNonNegative(raw.totalTokens) ?? 0;
  const sessions = finiteNonNegative(raw.sessions) ?? 0;
  return {
    today: Math.round(today * 100) / 100,
    sevenDay: Math.round(sevenDay * 100) / 100,
    total: Math.round(total * 100) / 100,
    totalTokens: Math.round(totalTokens),
    sessions: Math.round(sessions),
  };
}

function cleanCreditsLeft(raw: unknown): PhoneUsageCreditsLeft | undefined {
  if (!isRecord(raw)) return undefined;
  const remaining = finiteNonNegative(raw.remaining);
  const updatedAt = finiteNonNegative(raw.updatedAt);
  const unlimited = raw.unlimited === true;
  if (updatedAt === null || (!unlimited && remaining === null)) return undefined;
  return { ...(remaining === null ? {} : { remaining: Math.round(remaining * 100) / 100 }), unlimited, updatedAt: Math.round(updatedAt) };
}

export function cleanBalance(raw: unknown): PhoneUsageBalance | undefined {
  if (!isRecord(raw)) return undefined;
  const wallets = Array.isArray(raw.wallets)
    ? raw.wallets.map(cleanWallet).filter((item): item is PhoneUsageWallet => item !== null)
    : [];
  const credits = cleanCredits(raw.credits);
  const creditsLeft = credits && cleanCreditsLeft(raw.creditsLeft);
  if (wallets.length === 0 && !credits) return undefined;
  return {
    ...(typeof raw.available === "boolean" ? { available: raw.available } : {}),
    ...(wallets.length > 0 ? { wallets } : {}),
    ...(credits ? { credits } : {}),
    ...(creditsLeft ? { creditsLeft } : {}),
  };
}

export function cleanUsageError(raw: unknown): string | undefined {
  if (typeof raw !== "string") return undefined;
  const trimmed = raw.trim();
  if (!trimmed || trimmed === "noCredentials" || trimmed === "noSessions" || trimmed === "customEndpoint") return undefined;
  return trimmed.slice(0, 48);
}

export function cleanUsagePrefs(
  raw: unknown,
  normalizeProvider: (provider: string) => string | null,
  defaultWarnPercent: number,
): PhoneUsagePrefs | undefined {
  if (!isRecord(raw)) return undefined;
  const warnRaw = typeof raw.warnPercent === "number" && Number.isFinite(raw.warnPercent) ? raw.warnPercent : null;
  const warnPercent = warnRaw !== null ? Math.min(99, Math.max(50, Math.round(warnRaw))) : defaultWarnPercent;
  const show = raw.show === "remaining" ? "remaining" : "used";
  const hidden: string[] = [];
  if (Array.isArray(raw.hidden)) {
    const seen = new Set<string>();
    for (const item of raw.hidden) {
      if (typeof item !== "string") continue;
      const normalized = normalizeProvider(item);
      if (normalized && !seen.has(normalized)) {
        seen.add(normalized);
        hidden.push(normalized);
      }
    }
  }
  return {
    warnPercent,
    show,
    ...(hidden.length > 0 ? { hidden } : {}),
    ...(typeof raw.codexOfficialUsage === "boolean" ? { codexOfficialUsage: raw.codexOfficialUsage } : {}),
  };
}

export function balanceDigest(balance: PhoneUsageBalance | undefined): unknown {
  if (!balance) return null;
  return [
    balance.available ?? null,
    (balance.wallets ?? []).map((wallet) => [wallet.currency, wallet.total, wallet.toppedUp ?? null, wallet.granted ?? null]),
    balance.credits ? [balance.credits.today, balance.credits.sevenDay, balance.credits.total, balance.credits.totalTokens, balance.credits.sessions] : null,
    balance.creditsLeft ? [balance.creditsLeft.remaining ?? null, balance.creditsLeft.unlimited] : null,
  ];
}
