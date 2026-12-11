import { readString, removeItem, writeJson } from "../storage.ts";
import { parseRecommendedBundles, type RecommendedBundle } from "./recommend.ts";

export const ONBOARDING_BUNDLE_STORAGE_KEY = "fuyu-onboarding-bundle";

export function storedOnboardingBundle(): string | null {
  return readString(ONBOARDING_BUNDLE_STORAGE_KEY);
}

export function parseOnboardingBundles(stored: string | null): RecommendedBundle[] {
  if (stored === null) return [];
  try {
    return parseRecommendedBundles(JSON.parse(stored));
  } catch {
    return [];
  }
}

export function saveOnboardingBundles(bundles: readonly RecommendedBundle[]) {
  if (bundles.length > 0) writeJson(ONBOARDING_BUNDLE_STORAGE_KEY, bundles);
  else removeItem(ONBOARDING_BUNDLE_STORAGE_KEY);
}
