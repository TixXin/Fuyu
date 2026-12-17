import {
  canonicalUsageProvider,
  hasExhaustedModelWindow,
  isBalanceDepleted,
  QUOTA_WARN_PERCENT,
  tightestUsageWindow,
  type AgentUsageItem,
  type DesktopUsagePrefs,
  type UsageShowMode,
} from "./agentUsage.ts";

export type UsageShowChoice = "auto" | UsageShowMode;
export type UsageSortMode = "default" | "tightest";

export type DesktopAgentFilterPrefs = {
  customized: boolean;
  hidden: string[];
  pinned: string[];
};

export type MobileUsagePrefs = {
  customized: boolean;
  hidden: string[];
  pinned: string[];
  show: UsageShowChoice;
  sort: UsageSortMode;
  byDesktop: Record<string, DesktopAgentFilterPrefs>;
};

export const DEFAULT_DESKTOP_FILTER: DesktopAgentFilterPrefs = Object.freeze({
  customized: false,
  hidden: [],
  pinned: [],
});

export const DEFAULT_MOBILE_USAGE_PREFS: MobileUsagePrefs = Object.freeze({
  customized: false,
  hidden: [],
  pinned: [],
  show: "auto",
  sort: "default",
  byDesktop: Object.freeze({}),
});

function cleanProviderList(raw: unknown): string[] {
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

function cleanDesktopEntry(raw: unknown): DesktopAgentFilterPrefs | null {
  if (!raw || typeof raw !== "object" || Array.isArray(raw)) return null;
  const obj = raw as Record<string, unknown>;
  const customized = obj.customized === true;
  const hidden = cleanProviderList(obj.hidden);
  const pinned = cleanProviderList(obj.pinned);
  return { customized, hidden, pinned };
}

function cleanDesktopId(desktopId: string | null | undefined): string | null {
  if (typeof desktopId !== "string") return null;
  const trimmed = desktopId.trim();
  return trimmed ? trimmed : null;
}

export function normalizeMobileUsagePrefs(raw: unknown): MobileUsagePrefs {
  if (!raw || typeof raw !== "object" || Array.isArray(raw)) return DEFAULT_MOBILE_USAGE_PREFS;
  const obj = raw as Record<string, unknown>;
  const show: UsageShowChoice = obj.show === "used" || obj.show === "remaining" ? obj.show : "auto";
  const sort: UsageSortMode = obj.sort === "tightest" ? "tightest" : "default";
  const customized = obj.customized === true;
  const hidden = cleanProviderList(obj.hidden);
  const pinned = cleanProviderList(obj.pinned);
  const byDesktop: Record<string, DesktopAgentFilterPrefs> = {};
  if (obj.byDesktop && typeof obj.byDesktop === "object" && !Array.isArray(obj.byDesktop)) {
    for (const [key, value] of Object.entries(obj.byDesktop as Record<string, unknown>)) {
      const id = cleanDesktopId(key);
      const entry = id ? cleanDesktopEntry(value) : null;
      if (id && entry) byDesktop[id] = entry;
    }
  }
  return { customized, hidden, pinned, show, sort, byDesktop };
}

export function desktopFilterOf(prefs: MobileUsagePrefs, desktopId?: string | null): DesktopAgentFilterPrefs {
  const id = cleanDesktopId(desktopId);
  if (id && Object.prototype.hasOwnProperty.call(prefs.byDesktop, id)) {
    return prefs.byDesktop[id];
  }
  return { customized: prefs.customized, hidden: prefs.hidden, pinned: prefs.pinned };
}

export function isInactiveZeroCredits(item: AgentUsageItem): boolean {
  if (item.fiveHour || item.sevenDay || (item.models && item.models.length > 0)) return false;
  if (item.balance?.wallets && item.balance.wallets.length > 0) return false;
  const credits = item.balance?.credits;
  if (!credits) return false;
  return credits.today === 0 && credits.sevenDay === 0;
}

function urgencyScore(item: AgentUsageItem, warnPercent: number, now?: number): [number, number] {
  const top = tightestUsageWindow(item, warnPercent, now);
  const depleted = isBalanceDepleted(item);
  const partial = hasExhaustedModelWindow(item, warnPercent, now);
  const tier =
    top?.level === "exhausted" || depleted
      ? 4
      : partial
        ? 3
        : top?.level === "warn"
          ? 2
          : !top && !item.balance && Boolean(item.error)
            ? 1
            : 0;
  const used = top ? top.used : depleted ? 100 : -1;
  return [tier, used];
}

export type ResolveUsageAgentsOptions = {
  desktopId?: string | null;
  now?: number;
};

export function resolveVisibleUsageAgents(
  agents: readonly AgentUsageItem[],
  prefs: MobileUsagePrefs,
  desktopPrefs?: DesktopUsagePrefs,
  options?: ResolveUsageAgentsOptions,
): {
  visible: AgentUsageItem[];
  hiddenSet: Set<string>;
  hiddenCount: number;
  pinnedSet: Set<string>;
  showMode: UsageShowMode;
  sortMode: UsageSortMode;
  hasCustom: boolean;
} {
  const filter = desktopFilterOf(prefs, options?.desktopId);
  const hiddenSet = new Set<string>();
  if (filter.customized) {
    for (const id of filter.hidden) hiddenSet.add(canonicalUsageProvider(id));
  } else {
    for (const id of desktopPrefs?.hidden ?? []) hiddenSet.add(canonicalUsageProvider(id));
    for (const item of agents) {
      if (isInactiveZeroCredits(item)) hiddenSet.add(canonicalUsageProvider(item.provider));
    }
  }
  const pinnedOrder = new Map<string, number>();
  filter.pinned.forEach((id, index) => {
    const key = canonicalUsageProvider(id);
    if (key && !pinnedOrder.has(key)) pinnedOrder.set(key, index);
  });
  const pinnedSet = new Set<string>(pinnedOrder.keys());

  const warnPercent = desktopPrefs?.warnPercent ?? QUOTA_WARN_PERCENT;
  const now = options?.now;
  const filtered = agents
    .map((item, index) => ({ item, index, id: canonicalUsageProvider(item.provider) }))
    .filter(({ id }) => !hiddenSet.has(id));

  const sortMode: UsageSortMode = prefs.sort === "tightest" ? "tightest" : "default";
  const urgency =
    sortMode === "tightest"
      ? new Map(filtered.map(({ item, id }) => [id, urgencyScore(item, warnPercent, now)]))
      : null;

  filtered.sort((a, b) => {
    const aPin = pinnedOrder.get(a.id);
    const bPin = pinnedOrder.get(b.id);
    if (aPin !== undefined && bPin !== undefined) return aPin - bPin;
    if (aPin !== undefined) return -1;
    if (bPin !== undefined) return 1;
    if (urgency) {
      const [aTier, aUsed] = urgency.get(a.id) ?? [0, -1];
      const [bTier, bUsed] = urgency.get(b.id) ?? [0, -1];
      if (aTier !== bTier) return bTier - aTier;
      if (aUsed !== bUsed) return bUsed - aUsed;
    }
    return a.index - b.index;
  });

  const visible = filtered.map((entry) => entry.item);
  const hiddenCount = agents.length - visible.length;
  const showMode: UsageShowMode = prefs.show === "auto" ? (desktopPrefs?.show ?? "used") : prefs.show;
  const hasCustom = filter.customized || filter.pinned.length > 0 || prefs.show !== "auto" || sortMode !== "default";
  return { visible, hiddenSet, hiddenCount, pinnedSet, showMode, sortMode, hasCustom };
}

function writeDesktopFilter(current: MobileUsagePrefs, desktopId: string | null | undefined, next: DesktopAgentFilterPrefs): MobileUsagePrefs {
  const id = cleanDesktopId(desktopId);
  if (!id) {
    return {
      ...current,
      customized: next.customized,
      hidden: next.hidden,
      pinned: next.pinned,
    };
  }
  return {
    ...current,
    byDesktop: {
      ...current.byDesktop,
      [id]: next,
    },
  };
}

export function toggleUsageProviderPref(
  current: MobileUsagePrefs,
  provider: string,
  agents: readonly AgentUsageItem[],
  desktopPrefs?: DesktopUsagePrefs,
  desktopId?: string | null,
): MobileUsagePrefs {
  const target = canonicalUsageProvider(provider);
  if (!target) return current;
  const filter = desktopFilterOf(current, desktopId);
  const { hiddenSet } = resolveVisibleUsageAgents(agents, current, desktopPrefs, { desktopId });
  const nextHidden = new Set(hiddenSet);
  const hiding = !nextHidden.has(target);
  if (hiding) nextHidden.add(target);
  else nextHidden.delete(target);
  const nextPinned = hiding ? filter.pinned.filter((id) => canonicalUsageProvider(id) !== target) : filter.pinned;
  return writeDesktopFilter(current, desktopId, {
    customized: true,
    hidden: [...nextHidden],
    pinned: nextPinned,
  });
}

export function toggleUsagePinPref(
  current: MobileUsagePrefs,
  provider: string,
  agents: readonly AgentUsageItem[],
  desktopPrefs?: DesktopUsagePrefs,
  desktopId?: string | null,
): MobileUsagePrefs {
  const target = canonicalUsageProvider(provider);
  if (!target) return current;
  const filter = desktopFilterOf(current, desktopId);
  const isPinned = filter.pinned.some((id) => canonicalUsageProvider(id) === target);
  const nextPinned = isPinned
    ? filter.pinned.filter((id) => canonicalUsageProvider(id) !== target)
    : [...filter.pinned, target];
  if (isPinned) {
    return writeDesktopFilter(current, desktopId, {
      ...filter,
      pinned: nextPinned,
    });
  }
  const { hiddenSet } = resolveVisibleUsageAgents(agents, current, desktopPrefs, { desktopId });
  if (hiddenSet.has(target)) {
    const nextHidden = new Set(hiddenSet);
    nextHidden.delete(target);
    return writeDesktopFilter(current, desktopId, {
      customized: true,
      hidden: [...nextHidden],
      pinned: nextPinned,
    });
  }
  return writeDesktopFilter(current, desktopId, {
    ...filter,
    pinned: nextPinned,
  });
}

export function resetUsagePrefsForDesktop(current: MobileUsagePrefs, desktopId?: string | null): MobileUsagePrefs {
  const id = cleanDesktopId(desktopId);
  if (!id) {
    return {
      ...DEFAULT_MOBILE_USAGE_PREFS,
      byDesktop: current.byDesktop,
    };
  }
  const rest = { ...current.byDesktop };
  delete rest[id];
  const hasLegacy = current.customized || current.hidden.length > 0 || current.pinned.length > 0;
  return {
    customized: false,
    hidden: [],
    pinned: [],
    show: "auto",
    sort: "default",
    byDesktop: hasLegacy ? { ...rest, [id]: { customized: false, hidden: [], pinned: [] } } : rest,
  };
}

export function pruneUsageDesktopPref(current: MobileUsagePrefs, desktopId: string): MobileUsagePrefs {
  const id = cleanDesktopId(desktopId);
  if (!id || !Object.prototype.hasOwnProperty.call(current.byDesktop, id)) return current;
  const nextByDesktop = { ...current.byDesktop };
  delete nextByDesktop[id];
  return { ...current, byDesktop: nextByDesktop };
}
