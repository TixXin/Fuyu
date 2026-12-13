import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { openUrl } from "@tauri-apps/plugin-opener";
import type { QuotaWindowSub } from "./windowSubs";

export const OFFICIAL_RESET_FEED_UPDATED_EVENT = "official-reset-feed-updated";
export const QUOTA_RESET_SUBS_UPDATED_EVENT = "quota-reset-subs-changed";

export type ResetProvider = "codex" | "antigravity" | "claude";

export type ResetEventKind =
  | "globalResetCompleted"
  | "globalResetScheduled"
  | "bankedResetGranted"
  | "bankedResetExpiring";

export type ResetConfidence = "confirmed" | "provisional";

export type OfficialResetEvent = {
  id: string;
  provider: ResetProvider;
  kind: ResetEventKind;
  confidence: ResetConfidence;
  announcedAt: number;
  effectiveAt: number | null;
  expiresAt: number | null;
  plans: string[];
  models: string[];
  title: string;
  summary: string;
  sourceUrl: string | null;
  redeemUrl: string | null;
  sourceAuthor: string | null;
  sourceName: string;
  leadMinutes: number | null;
};

export type ResetFeedSnapshot = {
  events: OfficialResetEvent[];
  checkedAt: number | null;
  lastOkAt: number | null;
  source: string | null;
  error: string | null;
};

export type ResetFeedCheckResult = {
  snapshot: ResetFeedSnapshot;
  freshEvents: OfficialResetEvent[];
  baselineInitialized: boolean;
};

export function getOfficialResetFeed(): Promise<ResetFeedSnapshot> {
  return invoke<ResetFeedSnapshot>("get_official_reset_feed");
}

export function checkOfficialResetFeed(force = false): Promise<ResetFeedCheckResult> {
  return invoke<ResetFeedCheckResult>("check_official_reset_feed", { force });
}

export function listenOfficialResetFeedUpdated(onChange: (snapshot: ResetFeedSnapshot) => void) {
  return listen<ResetFeedSnapshot>(OFFICIAL_RESET_FEED_UPDATED_EVENT, ({ payload }) => onChange(payload));
}

export function getQuotaResetSubs(): Promise<QuotaWindowSub[]> {
  return invoke<QuotaWindowSub[]>("get_quota_reset_subs");
}

export function setQuotaResetSubs(subs: readonly QuotaWindowSub[]): Promise<QuotaWindowSub[]> {
  return invoke<QuotaWindowSub[]>("set_quota_reset_subs", { subs });
}

export function listenQuotaResetSubsChanged(onChange: (subs: QuotaWindowSub[]) => void) {
  return listen<QuotaWindowSub[]>(QUOTA_RESET_SUBS_UPDATED_EVENT, ({ payload }) => onChange(payload));
}

export function openResetFeedUrl(url: string) {
  const trimmed = url.trim();
  if (/^https?:\/\//i.test(trimmed)) {
    void openUrl(trimmed).catch((error: unknown) => console.error("Failed to open the reset link", error));
  }
}
