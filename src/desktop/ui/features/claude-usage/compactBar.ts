import type { AgentUsage, UsageWindow } from "../../lib/agent-usage/types";
import { liveUsage } from "../../lib/agent-usage/usage.ts";
import { isUsageStale, shownPercent, USAGE_PROVIDERS, usageColor, type UsageProvider } from "./usageRing.ts";

export type CollapsedUsageBarMode = "off" | "high" | "always";

export const COLLAPSED_USAGE_BAR_MODES: readonly CollapsedUsageBarMode[] = ["off", "high", "always"];
export const COLLAPSED_USAGE_BAR_THRESHOLDS = [60, 70, 75, 80, 90] as const;
export const DEFAULT_COLLAPSED_USAGE_BAR_THRESHOLD = 75;
export const COMPACT_USAGE_BAR_ITEM_ID = "usage:compact-bar";
export const COMPACT_USAGE_BAR_HINT = "usage.compact-bar";
export const COMPACT_USAGE_BAR_WIDTH = 58;

export type CompactUsageLevel = "normal" | "warn" | "danger" | "stale";

export type CompactUsageEntry = {
  provider: UsageProvider;
  usage: AgentUsage | null;
};

export type CompactUsageReading = {
  provider: UsageProvider;
  usage: AgentUsage;
  windowKey: string;
  used: number;
  displayPercent: number;
  fillRatio: number;
  level: CompactUsageLevel;
  color: string;
  stale: boolean;
};

export type PickCompactUsageOptions = {
  mode: CollapsedUsageBarMode;
  threshold?: number;
  remaining?: boolean;
};

const FALLBACK_PROVIDER_IDS = new Set(["claudeCode", "codex"]);

export function normalizeCollapsedUsageBarMode(value: unknown): CollapsedUsageBarMode {
  return value === "high" || value === "always" ? value : "off";
}

export function normalizeCollapsedUsageBarThreshold(value: unknown): number {
  if (typeof value === "number" && Number.isFinite(value)) {
    const rounded = Math.round(value);
    if ((COLLAPSED_USAGE_BAR_THRESHOLDS as readonly number[]).includes(rounded)) return rounded;
  }
  return DEFAULT_COLLAPSED_USAGE_BAR_THRESHOLD;
}

export function compactBarProviders(enabledProviders: readonly UsageProvider[]): UsageProvider[] {
  if (enabledProviders.length > 0) return [...enabledProviders];
  return USAGE_PROVIDERS.filter((provider) => FALLBACK_PROVIDER_IDS.has(provider.id));
}

export function tightestUsageWindow(usage: AgentUsage): { key: string; window: UsageWindow } | null {
  const primary: { key: string; window: UsageWindow }[] = [
    ...(usage.fiveHour ? [{ key: "fiveHour", window: usage.fiveHour }] : []),
    ...(usage.sevenDay ? [{ key: "sevenDay", window: usage.sevenDay }] : []),
  ];
  const candidates = primary.length > 0
    ? primary
    : usage.models.map((window) => ({ key: window.name, window }));
  let best: { key: string; window: UsageWindow } | null = null;
  for (const item of candidates) {
    if (!best || item.window.used > best.window.used) best = item;
  }
  return best;
}

export function compactUsageLevel(used: number, stale: boolean): CompactUsageLevel {
  if (stale) return "stale";
  if (used >= 90) return "danger";
  if (used >= 70) return "warn";
  return "normal";
}

export function pickCompactUsageBar(
  entries: readonly CompactUsageEntry[],
  now: number,
  options: PickCompactUsageOptions,
): CompactUsageReading | null {
  if (options.mode === "off") return null;
  const threshold = normalizeCollapsedUsageBarThreshold(options.threshold);
  const remaining = Boolean(options.remaining);
  let best: { provider: UsageProvider; usage: AgentUsage; windowKey: string; used: number; stale: boolean } | null = null;

  for (const { provider, usage } of entries) {
    if (!usage) continue;
    const live = liveUsage(usage, now);
    const tightest = tightestUsageWindow(live);
    if (!tightest) continue;
    const stale = isUsageStale(live, now);
    if (!best) {
      best = { provider, usage: live, windowKey: tightest.key, used: tightest.window.used, stale };
      continue;
    }
    if (best.stale && !stale) {
      best = { provider, usage: live, windowKey: tightest.key, used: tightest.window.used, stale };
    } else if (best.stale === stale && tightest.window.used > best.used) {
      best = { provider, usage: live, windowKey: tightest.key, used: tightest.window.used, stale };
    }
  }

  if (!best) return null;
  if (options.mode === "high" && (best.stale || best.used < threshold)) return null;

  const clampedUsed = Math.min(100, Math.max(0, best.used));
  const shown = shownPercent(clampedUsed, remaining);
  return {
    provider: best.provider,
    usage: best.usage,
    windowKey: best.windowKey,
    used: best.used,
    displayPercent: Math.round(shown),
    fillRatio: Math.min(1, Math.max(0, shown / 100)),
    level: compactUsageLevel(best.used, best.stale),
    color: usageColor(best.used, best.stale, best.provider.color),
    stale: best.stale,
  };
}
