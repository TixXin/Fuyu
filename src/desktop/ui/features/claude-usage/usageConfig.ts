import { asksWhenStale } from "../../lib/agent-usage/staleCheck.ts";
import {
  COMPACT_USAGE_BAR_ITEM_ID,
  DEFAULT_COLLAPSED_USAGE_BAR_THRESHOLD,
  normalizeCollapsedUsageBarMode,
  normalizeCollapsedUsageBarThreshold,
  type CollapsedUsageBarMode,
} from "./compactBar.ts";
import {
  HOVER_ONLY_ITEM_ID,
  needsHoverOnlyGauge,
  shownHoverProviders,
  shownUsageProviders,
  showsWorkbuddyItem,
  usageItemId,
  WORKBUDDY_ITEM_ID,
  type AllUsageProviderId,
} from "./usageRing.ts";

export type UsageShow = "used" | "remaining";

export const USAGE_INTERVAL = { min: 5, max: 120 } as const;

export const USAGE_CONFIG_DEFAULTS = {
  claudeCode: true,
  codex: false,
  antigravity: false,
  glm: false,
  kimi: false,
  cursor: false,
  workbuddy: false,
  dsh: false,
  show: "used",
  collapsedBar: "off",
  collapsedBarThreshold: DEFAULT_COLLAPSED_USAGE_BAR_THRESHOLD,
  askAnthropic: false,
  askWhenStale: true,
  proxy: "",
  intervalMinutes: 5,
} as const satisfies Record<string, boolean | number | string>;

export type UsageConfigKey = keyof typeof USAGE_CONFIG_DEFAULTS;

export type UsageConfig = {
  providers: Record<AllUsageProviderId, boolean>;
  show: UsageShow;
  collapsedBar: CollapsedUsageBarMode;
  collapsedBarThreshold: number;
  askAnthropic: boolean;
  askWhenStale: boolean;
  proxy: string;
  intervalMinutes: number;
};

export function usageConfig(raw: Readonly<Record<string, unknown>>): UsageConfig {
  const shown = new Set([
    ...shownUsageProviders(raw).map((provider) => provider.id),
    ...shownHoverProviders(raw).map((provider) => provider.id),
  ]);
  const interval = typeof raw.intervalMinutes === "number" && Number.isFinite(raw.intervalMinutes) ? Math.round(raw.intervalMinutes) : USAGE_CONFIG_DEFAULTS.intervalMinutes;
  return {
    providers: {
      claudeCode: shown.has("claudeCode"),
      codex: shown.has("codex"),
      antigravity: shown.has("antigravity"),
      glm: shown.has("glm"),
      kimi: shown.has("kimi"),
      cursor: shown.has("cursor"),
      workbuddy: shown.has("workbuddy"),
      dsh: shown.has("dsh"),
    },
    show: raw.show === "remaining" ? "remaining" : "used",
    collapsedBar: normalizeCollapsedUsageBarMode(raw.collapsedBar),
    collapsedBarThreshold: normalizeCollapsedUsageBarThreshold(raw.collapsedBarThreshold),
    askAnthropic: raw.askAnthropic === true,
    askWhenStale: asksWhenStale(raw),
    proxy: typeof raw.proxy === "string" ? raw.proxy : "",
    intervalMinutes: Math.min(USAGE_INTERVAL.max, Math.max(USAGE_INTERVAL.min, interval)),
  };
}

export function storedValue(key: UsageConfigKey, value: boolean | number | string): boolean | number | string | null {
  return value === USAGE_CONFIG_DEFAULTS[key] ? null : value;
}

export function activeUsageGaugeIds(raw: Readonly<Record<string, unknown>>): string[] {
  const ids = shownUsageProviders(raw).map((provider) => usageItemId(provider));
  if (showsWorkbuddyItem(raw)) ids.push(WORKBUDDY_ITEM_ID);
  if (needsHoverOnlyGauge(raw)) ids.push(HOVER_ONLY_ITEM_ID);
  if (normalizeCollapsedUsageBarMode(raw.collapsedBar) !== "off") ids.push(COMPACT_USAGE_BAR_ITEM_ID);
  return ids;
}
