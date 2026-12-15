import {
  cleanUsageBalance,
  formatCreditNumber,
  formatWalletAmount,
  isBalanceDepleted,
  parseFailureReason,
  windowLabelKey,
  type SessionFailureReason,
  type SessionStopNotice,
  type UsageBalance,
  type UsageCredits,
  type UsageWallet,
  type UsageWindowLabelKey,
} from "./agentUsageExtra.ts";

export {
  cleanUsageBalance,
  formatCreditNumber,
  formatWalletAmount,
  isBalanceDepleted,
  parseFailureReason,
  windowLabelKey,
  type SessionFailureReason,
  type SessionStopNotice,
  type UsageBalance,
  type UsageCredits,
  type UsageWallet,
  type UsageWindowLabelKey,
};

export const QUOTA_WARN_PERCENT = 80;
export const QUOTA_EXHAUSTED_PERCENT = 100;
export const USAGE_STALE_MS = 15 * 60_000;

export type UsageWindow = {
  name: string;
  used: number;
  resetsAt: number | null;
};

export type AgentUsageItem = {
  provider: string;
  updatedAt: number | null;
  fiveHour: UsageWindow | null;
  sevenDay: UsageWindow | null;
  models?: UsageWindow[];
  balance?: UsageBalance;
  plan?: string;
  stale?: boolean;
};

export type AgentUsageData = {
  agents: AgentUsageItem[];
  readAt: number;
};

export type UsageLevel = "normal" | "warn" | "exhausted";

export type QuotaWindowEntry = {
  key: string;
  kind: "fiveHour" | "sevenDay" | "model";
  name: string;
  used: number;
  resetsAt: number | null;
  level: UsageLevel;
};

export type SessionUsageBadge = {
  window: QuotaWindowEntry;
  level: "warn" | "exhausted";
};

export type SessionQuotaStop = {
  exhausted: true;
  provider: string;
  resetsAt: number | null;
  used: number | null;
  fromUsage: boolean;
};

const PROVIDER_ALIAS: Record<string, string> = {
  claude: "claudeCode",
  claudecode: "claudeCode",
  "claude-code": "claudeCode",
  codex: "codex",
  antigravity: "antigravity",
  agy: "antigravity",
  cursor: "cursor",
  glm: "glm",
  kimi: "kimiCode",
  kimicode: "kimiCode",
  "kimi-code": "kimiCode",
  workbuddy: "workbuddy",
  dsh: "dsh",
  openrouter: "openrouter",
  newapi: "newapi",
  sub2api: "sub2api",
};

const MONTHS_EN = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"];

const QUOTA_ERROR_PATTERNS = [
  /\b(?:usage|rate|5[- ]?hour|weekly)\s+limit\b/i,
  /\b(?:quota|usage)\s+(?:exceeded|reached|exhausted|depleted)\b/i,
  /\bout\s+of\s+(?:quota|credits?|usage)\b/i,
  /\bhit\s+(?:your|the)\s+(?:usage\s+)?limit\b/i,
  /\binsufficient_quota\b/i,
  /\bcredit\s+balance\s+is\s+too\s+low\b/i,
  /额度(?:已)?用完|用量(?:已)?达(?:到)?上限|达到额度上限|超出配额/,
];

const isRecord = (value: unknown): value is Record<string, unknown> =>
  typeof value === "object" && value !== null && !Array.isArray(value);

function finiteNumber(value: unknown): number | null {
  return typeof value === "number" && Number.isFinite(value) ? value : null;
}

function clampUsed(value: number): number {
  const clamped = Math.min(100, Math.max(0, value));
  return Math.round(clamped * 10) / 10;
}

export function supportsAgentUsage(about: { methods?: readonly string[] } | null | undefined): boolean {
  return Boolean(about?.methods?.includes("agents.usage"));
}

export function canonicalUsageProvider(provider: string): string {
  const trimmed = provider.trim();
  if (!trimmed) return "";
  return PROVIDER_ALIAS[trimmed.toLowerCase()] ?? trimmed;
}

function cleanWindow(raw: unknown, updatedAt: number | null, now: number): UsageWindow | null {
  if (!isRecord(raw)) return null;
  const used = finiteNumber(raw.used);
  if (used === null) return null;
  const resetsAt = finiteNumber(raw.resetsAt);
  if (updatedAt !== null && resetsAt !== null && updatedAt < resetsAt && resetsAt <= now) return null;
  const name = typeof raw.name === "string" ? raw.name.trim().slice(0, 64) : "";
  return { name, used: clampUsed(used), resetsAt };
}

function cleanAgentItem(raw: unknown, now: number): AgentUsageItem | null {
  if (!isRecord(raw) || typeof raw.provider !== "string") return null;
  const provider = canonicalUsageProvider(raw.provider);
  if (!provider) return null;
  const updatedAt = finiteNumber(raw.updatedAt);
  const fiveHour = cleanWindow(raw.fiveHour, updatedAt, now);
  const sevenDay = cleanWindow(raw.sevenDay, updatedAt, now);
  const models = Array.isArray(raw.models)
    ? raw.models.map((item) => cleanWindow(item, updatedAt, now)).filter((item): item is UsageWindow => item !== null)
    : [];
  const balance = cleanUsageBalance(raw.balance);
  if (!fiveHour && !sevenDay && models.length === 0 && !balance) return null;
  const plan = typeof raw.plan === "string" && raw.plan.trim() ? raw.plan.trim().slice(0, 48) : undefined;
  const stale = raw.stale === true || (updatedAt !== null && now - updatedAt > USAGE_STALE_MS);
  return {
    provider,
    updatedAt,
    fiveHour,
    sevenDay,
    ...(models.length > 0 ? { models } : {}),
    ...(balance ? { balance } : {}),
    ...(plan ? { plan } : {}),
    ...(stale ? { stale: true } : {}),
  };
}

export function readAgentUsage(raw: unknown, now = Date.now()): AgentUsageData {
  if (!isRecord(raw)) return { agents: [], readAt: now };
  const readAt = finiteNumber(raw.readAt) ?? now;
  const list = Array.isArray(raw.agents) ? raw.agents : [];
  const byProvider = new Map<string, AgentUsageItem>();
  for (const item of list) {
    const cleaned = cleanAgentItem(item, now);
    if (cleaned) byProvider.set(cleaned.provider, cleaned);
  }
  return { agents: [...byProvider.values()], readAt };
}

export function usageLevel(used: number): UsageLevel {
  if (used >= QUOTA_EXHAUSTED_PERCENT) return "exhausted";
  if (used >= QUOTA_WARN_PERCENT) return "warn";
  return "normal";
}

export function usageWindowEntries(item: AgentUsageItem): QuotaWindowEntry[] {
  const entries: QuotaWindowEntry[] = [];
  if (item.fiveHour) {
    entries.push({
      key: "fiveHour",
      kind: "fiveHour",
      name: item.fiveHour.name,
      used: item.fiveHour.used,
      resetsAt: item.fiveHour.resetsAt,
      level: usageLevel(item.fiveHour.used),
    });
  }
  if (item.sevenDay) {
    entries.push({
      key: "sevenDay",
      kind: "sevenDay",
      name: item.sevenDay.name,
      used: item.sevenDay.used,
      resetsAt: item.sevenDay.resetsAt,
      level: usageLevel(item.sevenDay.used),
    });
  }
  (item.models ?? []).forEach((model, index) => {
    entries.push({
      key: `model:${index}`,
      kind: "model",
      name: model.name,
      used: model.used,
      resetsAt: model.resetsAt,
      level: usageLevel(model.used),
    });
  });
  return entries;
}

export function tightestUsageWindow(item: AgentUsageItem | null | undefined): QuotaWindowEntry | null {
  if (!item) return null;
  const entries = usageWindowEntries(item);
  let best: QuotaWindowEntry | null = null;
  for (const entry of entries) {
    if (!best || entry.used > best.used) {
      best = entry;
    } else if (entry.used === best.used && best.resetsAt === null && entry.resetsAt !== null) {
      best = entry;
    }
  }
  return best;
}

export function findProviderUsage(data: AgentUsageData | null | undefined, provider: string): AgentUsageItem | null {
  if (!data || !provider) return null;
  const wanted = canonicalUsageProvider(provider);
  return data.agents.find((item) => canonicalUsageProvider(item.provider) === wanted) ?? null;
}

export function shouldShowSessionUsageBadge(item: AgentUsageItem | null | undefined): SessionUsageBadge | null {
  const top = tightestUsageWindow(item);
  if (!top || top.level === "normal") return null;
  return { window: top, level: top.level };
}

export function formatUsagePercent(used: number): string {
  const clamped = Math.min(100, Math.max(0, Number.isFinite(used) ? used : 0));
  return `${Math.round(clamped)}%`;
}

export function formatResetClock(resetsAt: number | null, now: number, lang: "zh" | "en"): string | null {
  if (resetsAt === null || !Number.isFinite(resetsAt) || resetsAt <= now) return null;
  const target = new Date(resetsAt);
  const current = new Date(now);
  if (Number.isNaN(target.getTime()) || Number.isNaN(current.getTime())) return null;
  const pad = (n: number) => String(n).padStart(2, "0");
  const clock = `${pad(target.getHours())}:${pad(target.getMinutes())}`;
  const startOfToday = new Date(current.getFullYear(), current.getMonth(), current.getDate()).getTime();
  const startOfTarget = new Date(target.getFullYear(), target.getMonth(), target.getDate()).getTime();
  const dayDiff = Math.round((startOfTarget - startOfToday) / (24 * 60 * 60 * 1000));
  if (dayDiff === 0) return clock;
  if (dayDiff === 1) return lang === "zh" ? `明天 ${clock}` : `tomorrow ${clock}`;
  if (lang === "zh") return `${target.getMonth() + 1}月${target.getDate()}日 ${clock}`;
  return `${MONTHS_EN[target.getMonth()]} ${target.getDate()}, ${clock}`;
}

export function isQuotaErrorText(text: string | null | undefined): boolean {
  if (typeof text !== "string" || !text.trim()) return false;
  return QUOTA_ERROR_PATTERNS.some((pattern) => pattern.test(text));
}

export function latestTranscriptErrorText(
  messages: readonly { role: string; blocks: readonly { kind: string; message?: string }[] }[] | null | undefined,
): string | null {
  if (!messages || messages.length === 0) return null;
  const start = Math.max(0, messages.length - 3);
  for (let index = messages.length - 1; index >= start; index -= 1) {
    const blocks = messages[index]?.blocks;
    if (!Array.isArray(blocks)) continue;
    for (let b = blocks.length - 1; b >= 0; b -= 1) {
      const block = blocks[b];
      if (block?.kind === "error" && typeof block.message === "string" && block.message.trim()) {
        return block.message.trim();
      }
    }
  }
  return null;
}

export function detectSessionQuotaStop(input: {
  light: string | null | undefined;
  provider: string;
  usage: AgentUsageItem | null | undefined;
  failureReason?: string | null;
  lastErrorText?: string | null;
  lastReply?: string | null;
  now?: number;
}): SessionQuotaStop | null {
  if (input.light !== "failed") return null;
  const now = input.now ?? Date.now();
  const reason = parseFailureReason(input.failureReason);
  if (reason && reason !== "quota") return null;
  const entries = input.usage
    ? usageWindowEntries(input.usage).filter((entry) => entry.resetsAt === null || entry.resetsAt > now)
    : [];
  const exhausted = entries.filter((entry) => entry.used >= QUOTA_EXHAUSTED_PERCENT);
  if (exhausted.length > 0) {
    const picked = exhausted.reduce((best, current) => {
      if (best.resetsAt === null) return current;
      if (current.resetsAt === null) return best;
      return current.resetsAt > best.resetsAt ? current : best;
    });
    return {
      exhausted: true,
      provider: canonicalUsageProvider(input.provider),
      resetsAt: picked.resetsAt,
      used: picked.used,
      fromUsage: true,
    };
  }
  if (reason === "quota" || isBalanceDepleted(input.usage) || isQuotaErrorText(input.lastErrorText) || isQuotaErrorText(input.lastReply)) {
    const top = tightestUsageWindow(input.usage);
    const resetsAt = top && (top.resetsAt === null || top.resetsAt > now) ? top.resetsAt : null;
    return {
      exhausted: true,
      provider: canonicalUsageProvider(input.provider),
      resetsAt,
      used: top?.used ?? null,
      fromUsage: isBalanceDepleted(input.usage),
    };
  }
  return null;
}

export function detectSessionStopNotice(input: {
  light: string | null | undefined;
  provider: string;
  usage: AgentUsageItem | null | undefined;
  failureReason?: string | null;
  lastErrorText?: string | null;
  lastReply?: string | null;
  now?: number;
}): SessionStopNotice | null {
  if (input.light !== "failed") return null;
  const now = input.now ?? Date.now();
  const provider = canonicalUsageProvider(input.provider);
  const reason = parseFailureReason(input.failureReason);
  const top = tightestUsageWindow(input.usage);
  const activeReset = top && (top.resetsAt === null || top.resetsAt > now) ? top.resetsAt : null;
  if (reason === "rateLimit") {
    return { kind: "rateLimit", provider, resetsAt: activeReset, fromReason: true };
  }
  if (reason === "network") {
    return { kind: "network", provider, resetsAt: null, fromReason: true };
  }
  if (reason === "stopped") {
    return { kind: "stopped", provider, resetsAt: null, fromReason: true };
  }
  if (reason === "other") return null;
  const quotaStop = detectSessionQuotaStop(input);
  if (!quotaStop) return null;
  return {
    kind: "quota",
    provider: quotaStop.provider,
    resetsAt: quotaStop.resetsAt,
    balanceDepleted: isBalanceDepleted(input.usage),
    fromReason: reason === "quota",
  };
}
