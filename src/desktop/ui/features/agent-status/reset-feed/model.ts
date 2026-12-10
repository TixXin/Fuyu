import type { Translations } from "../../../i18n";
import type { OfficialResetEvent, ResetFeedSnapshot, ResetProvider } from "./api";
import type { OfficialResetSettings } from "./storage.ts";

const COMPLETED_BANNER_MS = 24 * 60 * 60 * 1000;
const OFFER_FRESH_BANNER_MS = 48 * 60 * 60 * 1000;
const OFFER_EXPIRING_BANNER_MS = 72 * 60 * 60 * 1000;

export const RESET_PROVIDER_LABELS: Record<ResetProvider, string> = {
  codex: "Codex",
  antigravity: "Antigravity",
  claude: "Claude",
};

const HIDDEN_PROVIDER_ID: Record<ResetProvider, string> = {
  codex: "codex",
  antigravity: "antigravity",
  claude: "claudeCode",
};

export function matchesResetSubscription(
  event: OfficialResetEvent,
  settings: OfficialResetSettings,
  hiddenProviders: readonly string[] = [],
): boolean {
  if (!settings.enabled) return false;
  if (!settings.providers[event.provider]) return false;
  if (hiddenProviders.includes(HIDDEN_PROVIDER_ID[event.provider])) return false;
  if (event.kind === "globalResetCompleted") return settings.events.completed;
  if (event.kind === "globalResetScheduled") return settings.events.scheduled;
  return settings.events.banked;
}

export function officialResetActionUrl(event: OfficialResetEvent): string | null {
  if ((event.kind === "bankedResetGranted" || event.kind === "bankedResetExpiring") && event.redeemUrl) {
    return event.redeemUrl;
  }
  return event.sourceUrl ?? event.redeemUrl ?? null;
}

export function activeBannerEvents(
  snapshot: ResetFeedSnapshot | null,
  settings: OfficialResetSettings,
  hiddenProviders: readonly string[],
  now: number,
): OfficialResetEvent[] {
  if (!snapshot || !settings.enabled) return [];
  const picked = snapshot.events.filter((event) => {
    if (!matchesResetSubscription(event, settings, hiddenProviders)) return false;
    if (event.kind === "globalResetCompleted") {
      return now >= event.announcedAt && now - event.announcedAt <= COMPLETED_BANNER_MS;
    }
    if (event.kind === "globalResetScheduled") {
      return event.effectiveAt !== null && event.effectiveAt > now;
    }
    if (event.kind === "bankedResetGranted" || event.kind === "bankedResetExpiring") {
      if (event.expiresAt !== null) {
        if (event.expiresAt <= now) return false;
        const left = event.expiresAt - now;
        return left <= OFFER_EXPIRING_BANNER_MS || now - event.announcedAt <= OFFER_FRESH_BANNER_MS;
      }
      return now - event.announcedAt <= OFFER_FRESH_BANNER_MS;
    }
    return false;
  });
  const rank = (event: OfficialResetEvent) => {
    if (event.kind === "bankedResetExpiring") return 0;
    if (event.kind === "globalResetScheduled") return 1;
    if (event.kind === "bankedResetGranted" && event.expiresAt !== null && event.expiresAt - now <= OFFER_EXPIRING_BANNER_MS) return 2;
    return 3;
  };
  return [...picked]
    .sort((a, b) => rank(a) - rank(b) || b.announcedAt - a.announcedAt)
    .slice(0, 2);
}

export function formatRemainingSpan(ms: number, text: Translations["agent"]["officialReset"]): string {
  const totalMinutes = Math.max(1, Math.ceil(ms / 60_000));
  if (totalMinutes < 60) return text.inMinutes(totalMinutes);
  const hours = Math.ceil(totalMinutes / 60);
  if (hours < 48) return text.inHours(hours);
  return text.inDays(Math.ceil(hours / 24));
}

export function officialResetText(
  event: OfficialResetEvent,
  text: Translations["agent"]["officialReset"],
  now = Date.now(),
): { title: string; label: string; short: string; body: string } {
  const name = RESET_PROVIDER_LABELS[event.provider];
  const provisional = event.confidence === "provisional";
  const prefix = (value: string) => (provisional ? text.provisional(value) : value);

  if (event.kind === "globalResetScheduled") {
    const span = event.leadMinutes
      ? text.inMinutes(event.leadMinutes)
      : event.effectiveAt && event.effectiveAt > now
        ? formatRemainingSpan(event.effectiveAt - now, text)
        : null;
    const label = prefix(span ? text.scheduledIn(name, span) : text.scheduled(name));
    const body = event.summary || event.title || label;
    return { title: label, label, short: text.shortScheduled, body };
  }

  if (event.kind === "bankedResetExpiring") {
    const span = event.expiresAt && event.expiresAt > now
      ? formatRemainingSpan(event.expiresAt - now, text)
      : event.leadMinutes
        ? formatRemainingSpan(event.leadMinutes * 60_000, text)
        : text.soon;
    const label = text.expiring(name, span);
    const body = event.redeemUrl ? `${event.summary || event.title} (${event.redeemUrl})` : event.summary || event.title || label;
    return { title: label, label, short: text.shortExpiring, body };
  }

  if (event.kind === "bankedResetGranted") {
    const label = prefix(text.banked(name));
    const suffix = event.expiresAt && event.expiresAt > now ? ` · ${text.expiresIn(formatRemainingSpan(event.expiresAt - now, text))}` : "";
    const body = event.redeemUrl ? `${event.summary || event.title}${suffix} (${event.redeemUrl})` : `${event.summary || event.title}${suffix}`;
    return { title: label, label, short: text.shortBanked, body };
  }

  const label = prefix(text.completed(name));
  const body = event.summary || event.title || label;
  return { title: label, label, short: text.shortReset, body };
}
