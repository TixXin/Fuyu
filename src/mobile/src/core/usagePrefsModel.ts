import { canonicalUsageProvider, type AgentUsageItem, type DesktopUsagePrefs, type UsageShowMode } from "./agentUsage.ts";

export type UsageShowChoice = "auto" | UsageShowMode;

export type MobileUsagePrefs = {
  customized: boolean;
  hidden: string[];
  show: UsageShowChoice;
};

export const DEFAULT_MOBILE_USAGE_PREFS: MobileUsagePrefs = Object.freeze({
  customized: false,
  hidden: [],
  show: "auto",
});

function cleanHiddenList(raw: unknown): string[] {
  if (!Array.isArray(raw)) return [];
  const seen = new Set<string>();
  const out: string[] = [];
  for (const item of raw) {
    if (typeof item !== "string") continue;
    const key = canonicalUsageProvider(item);
    if (key && !seen.has(key)) {
      seen.add(key);
      out.push(key);
    }
  }
  return out;
}

export function normalizeMobileUsagePrefs(raw: unknown): MobileUsagePrefs {
  if (!raw || typeof raw !== "object" || Array.isArray(raw)) return DEFAULT_MOBILE_USAGE_PREFS;
  const obj = raw as Record<string, unknown>;
  const show: UsageShowChoice = obj.show === "used" || obj.show === "remaining" ? obj.show : "auto";
  const customized = obj.customized === true;
  const hidden = cleanHiddenList(obj.hidden);
  return { customized, hidden, show };
}

export function isInactiveZeroCredits(item: AgentUsageItem): boolean {
  if (item.fiveHour || item.sevenDay || (item.models && item.models.length > 0)) return false;
  if (item.balance?.wallets && item.balance.wallets.length > 0) return false;
  const credits = item.balance?.credits;
  if (!credits) return false;
  return credits.today === 0 && credits.sevenDay === 0;
}

export function resolveVisibleUsageAgents(
  agents: readonly AgentUsageItem[],
  prefs: MobileUsagePrefs,
  desktopPrefs?: DesktopUsagePrefs,
): {
  visible: AgentUsageItem[];
  hiddenSet: Set<string>;
  hiddenCount: number;
  showMode: UsageShowMode;
} {
  const hiddenSet = new Set<string>();
  if (prefs.customized) {
    for (const id of prefs.hidden) hiddenSet.add(canonicalUsageProvider(id));
  } else {
    for (const id of desktopPrefs?.hidden ?? []) hiddenSet.add(canonicalUsageProvider(id));
    for (const item of agents) {
      if (isInactiveZeroCredits(item)) hiddenSet.add(canonicalUsageProvider(item.provider));
    }
  }
  const visible = agents.filter((item) => !hiddenSet.has(canonicalUsageProvider(item.provider)));
  const hiddenCount = agents.length - visible.length;
  const showMode: UsageShowMode = prefs.show === "auto" ? (desktopPrefs?.show ?? "used") : prefs.show;
  return { visible, hiddenSet, hiddenCount, showMode };
}

export function toggleUsageProviderPref(
  current: MobileUsagePrefs,
  provider: string,
  agents: readonly AgentUsageItem[],
  desktopPrefs?: DesktopUsagePrefs,
): MobileUsagePrefs {
  const target = canonicalUsageProvider(provider);
  if (!target) return current;
  const { hiddenSet } = resolveVisibleUsageAgents(agents, current, desktopPrefs);
  const nextHidden = new Set(hiddenSet);
  if (nextHidden.has(target)) nextHidden.delete(target);
  else nextHidden.add(target);
  return {
    ...current,
    customized: true,
    hidden: [...nextHidden],
  };
}
