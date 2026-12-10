import { readJson, writeJson } from "../../../lib/storage.ts";
import type { ResetCredit } from "../api";
import type { AgentUsages } from "../usage.ts";
import type { OfficialResetEvent, ResetFeedSnapshot, ResetProvider } from "./api";

export const CREDIT_REMINDERS_KEY = "fuyu-reset-credit-reminders";
export const CREDIT_EXPIRY_BUCKETS_HOURS = [1, 24, 72] as const;

const MAX_REMEMBERED_IDS = 200;
const EXPIRING_BANNER_MS = 72 * 3_600_000;
const CREDIT_PROVIDERS: readonly { provider: ResetProvider; hiddenId: string; read: (usages: AgentUsages) => ResetCredit[] | undefined }[] = [
  { provider: "claude", hiddenId: "claudeCode", read: (usages) => usages.claude?.resetCredits },
  { provider: "codex", hiddenId: "codex", read: (usages) => usages.codex?.resetCredits },
];

export type PersonalCreditEntry = {
  provider: ResetProvider;
  credit: ResetCredit;
};

export type CreditAdviceBanner = {
  id: string;
  kind: "holdCard" | "personalExpiring";
  provider: ResetProvider;
  tone: "warn";
  remaining: number;
  expiresAt: number | null;
  effectiveAt: number | null;
  url: string | null;
};

export function loadFiredCreditReminders(): string[] {
  const raw = readJson(CREDIT_REMINDERS_KEY);
  if (!Array.isArray(raw)) return [];
  return raw.filter((item): item is string => typeof item === "string" && item.length > 0).slice(-MAX_REMEMBERED_IDS);
}

export function saveFiredCreditReminders(ids: readonly string[]) {
  writeJson(CREDIT_REMINDERS_KEY, [...new Set(ids)].slice(-MAX_REMEMBERED_IDS));
}

export function collectPersonalCredits(
  usages: AgentUsages | undefined,
  hiddenProviders: readonly string[] = [],
  now = usages?.readAt ?? Date.now(),
): PersonalCreditEntry[] {
  if (!usages) return [];
  const out: PersonalCreditEntry[] = [];
  for (const spec of CREDIT_PROVIDERS) {
    if (hiddenProviders.includes(spec.hiddenId)) continue;
    for (const credit of spec.read(usages) ?? []) {
      if (credit.remaining <= 0) continue;
      if (credit.expiresAt !== null && credit.expiresAt <= now) continue;
      out.push({ provider: spec.provider, credit });
    }
  }
  return out;
}

function reminderKey(provider: ResetProvider, creditId: string, hours: number): string {
  return `credit-expiring:${provider}:${creditId}:${hours}h`;
}

export function takeExpiringCreditAlerts(
  usages: AgentUsages,
  firedIds: ReadonlySet<string>,
  hiddenProviders: readonly string[],
  now: number,
): { events: OfficialResetEvent[]; nextFiredIds: string[] } {
  const remembered = new Set(firedIds);
  const events: OfficialResetEvent[] = [];
  for (const { provider, credit } of collectPersonalCredits(usages, hiddenProviders, now)) {
    if (credit.expiresAt === null) continue;
    const leftMs = credit.expiresAt - now;
    if (leftMs <= 0) continue;
    const bucket = CREDIT_EXPIRY_BUCKETS_HOURS.find((hours) => leftMs <= hours * 3_600_000);
    if (bucket === undefined) continue;
    const key = reminderKey(provider, credit.id, bucket);
    if (remembered.has(key)) continue;
    for (const hours of CREDIT_EXPIRY_BUCKETS_HOURS) {
      if (hours >= bucket) remembered.add(reminderKey(provider, credit.id, hours));
    }
    events.push({
      id: key,
      provider,
      kind: "bankedResetExpiring",
      confidence: "confirmed",
      announcedAt: now,
      effectiveAt: null,
      expiresAt: credit.expiresAt,
      plans: ["personal"],
      models: ["all"],
      title: `${provider} reset credit expiring`,
      summary: "",
      sourceUrl: credit.redeemUrl,
      redeemUrl: credit.redeemUrl,
      sourceAuthor: null,
      sourceName: "personal-usage",
      leadMinutes: bucket * 60,
    });
  }
  return { events, nextFiredIds: [...remembered].slice(-MAX_REMEMBERED_IDS) };
}

export function creditAdviceBanners(
  usages: AgentUsages | undefined,
  snapshot: ResetFeedSnapshot | null,
  hiddenProviders: readonly string[],
  now: number,
): CreditAdviceBanner[] {
  const credits = collectPersonalCredits(usages, hiddenProviders, now);
  if (credits.length === 0) return [];
  const byProvider = new Map<ResetProvider, ResetCredit[]>();
  for (const entry of credits) {
    const list = byProvider.get(entry.provider) ?? [];
    list.push(entry.credit);
    byProvider.set(entry.provider, list);
  }
  const banners: CreditAdviceBanner[] = [];
  for (const [provider, list] of byProvider) {
    const remaining = list.reduce((sum, item) => sum + item.remaining, 0);
    const soonest = list
      .filter((item) => item.expiresAt !== null && item.expiresAt > now)
      .sort((a, b) => (a.expiresAt ?? Infinity) - (b.expiresAt ?? Infinity))[0];
    const scheduled = snapshot?.events.find(
      (event) =>
        event.provider === provider &&
        event.kind === "globalResetScheduled" &&
        event.effectiveAt !== null &&
        event.effectiveAt > now,
    );
    if (scheduled && scheduled.effectiveAt !== null) {
      banners.push({
        id: `advice-hold:${provider}:${scheduled.id}`,
        kind: "holdCard",
        provider,
        tone: "warn",
        remaining,
        expiresAt: soonest?.expiresAt ?? null,
        effectiveAt: scheduled.effectiveAt,
        url: scheduled.sourceUrl ?? soonest?.redeemUrl ?? list[0]?.redeemUrl ?? null,
      });
    }
    if (soonest && soonest.expiresAt !== null && soonest.expiresAt - now <= EXPIRING_BANNER_MS) {
      banners.push({
        id: `advice-expiring:${provider}:${soonest.id}`,
        kind: "personalExpiring",
        provider,
        tone: "warn",
        remaining,
        expiresAt: soonest.expiresAt,
        effectiveAt: null,
        url: soonest.redeemUrl,
      });
    }
  }
  return banners;
}
