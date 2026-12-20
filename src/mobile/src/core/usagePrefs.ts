import { useSyncExternalStore } from "react";
import { isDemoMode, onDemoModeChange } from "./demoGuard.ts";
import { readJsonNow, writeJson } from "./storage.ts";
import {
  DEFAULT_MOBILE_USAGE_PREFS,
  desktopFilterOf,
  isInactiveZeroCredits,
  normalizeMobileUsagePrefs,
  pruneUsageDesktopPref,
  resetUsagePrefsForDesktop,
  resolveVisibleUsageAgents,
  toggleUsagePinPref,
  toggleUsageProviderPref,
  type DesktopAgentFilterPrefs,
  type MobileUsagePrefs,
  type ResolveUsageAgentsOptions,
  type UsageShowChoice,
  type UsageSortMode,
} from "./usagePrefsModel.ts";

export {
  DEFAULT_MOBILE_USAGE_PREFS,
  desktopFilterOf,
  isInactiveZeroCredits,
  normalizeMobileUsagePrefs,
  pruneUsageDesktopPref,
  resetUsagePrefsForDesktop,
  resolveVisibleUsageAgents,
  toggleUsagePinPref,
  toggleUsageProviderPref,
  type DesktopAgentFilterPrefs,
  type MobileUsagePrefs,
  type ResolveUsageAgentsOptions,
  type UsageShowChoice,
  type UsageSortMode,
};

const STORAGE_KEY = "fuyu.usagePrefs.v1";

const listeners = new Set<() => void>();
let cached: MobileUsagePrefs | null = null;
let demoValue: MobileUsagePrefs | null = null;

function emit() {
  for (const listener of listeners) listener();
}

function readReal(): MobileUsagePrefs {
  if (cached === null) cached = normalizeMobileUsagePrefs(readJsonNow<unknown>(STORAGE_KEY));
  return cached;
}

onDemoModeChange(() => {
  if (demoValue !== null) {
    demoValue = null;
    emit();
  }
});

function get(): MobileUsagePrefs {
  return isDemoMode() ? (demoValue ?? readReal()) : readReal();
}

function subscribe(listener: () => void): () => void {
  listeners.add(listener);
  return () => {
    listeners.delete(listener);
  };
}

async function set(next: MobileUsagePrefs): Promise<void> {
  const clean = normalizeMobileUsagePrefs(next);
  if (isDemoMode()) {
    demoValue = clean;
    emit();
    return;
  }
  cached = clean;
  emit();
  await writeJson(STORAGE_KEY, clean);
}

async function forgetDesktop(desktopId: string): Promise<void> {
  const current = readReal();
  const next = pruneUsageDesktopPref(current, desktopId);
  if (next === current) return;
  cached = next;
  emit();
  await writeJson(STORAGE_KEY, next);
}

export const mobileUsagePrefs = {
  get,
  set,
  forgetDesktop,
  subscribe,
  useValue: () => useSyncExternalStore(subscribe, get, get),
};
