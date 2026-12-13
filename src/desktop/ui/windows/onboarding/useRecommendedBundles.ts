import { useEffect, useMemo, useSyncExternalStore } from "react";
import { marketV1 } from "@fuyu/plugin-services";
import { windowServices } from "../../features/plugin-kernel/services";
import { recommendedBundles, type RecommendedBundle } from "../../lib/onboarding-bundle/recommend";
import {
  ONBOARDING_BUNDLE_STORAGE_KEY,
  parseOnboardingBundles,
  saveOnboardingBundles,
  storedOnboardingBundle,
} from "../../lib/onboarding-bundle/storage";

const market = windowServices.get(marketV1);
const localListeners = new Set<() => void>();

function notifyLocal() {
  for (const listener of localListeners) listener();
}

function subscribe(notify: () => void) {
  const changed = (event: StorageEvent) => {
    if (event.key === ONBOARDING_BUNDLE_STORAGE_KEY || event.key === null) notify();
  };
  localListeners.add(notify);
  window.addEventListener("storage", changed);
  return () => {
    localListeners.delete(notify);
    window.removeEventListener("storage", changed);
  };
}

export function useRecommendedBundles(): RecommendedBundle[] {
  const stored = useSyncExternalStore(subscribe, storedOnboardingBundle, storedOnboardingBundle);

  useEffect(() => {
    let turn = 0;
    const publish = () => {
      const mine = (turn += 1);
      market.catalog().then(
        (snapshot) => {
          if (mine !== turn) return;
          saveOnboardingBundles(recommendedBundles(snapshot));
          notifyLocal();
        },
        () => undefined,
      );
    };
    publish();
    const offWatch = windowServices.watch(publish);
    const offMarket = market.on("changed", publish);
    return () => {
      turn += 1;
      offWatch();
      void offMarket();
    };
  }, []);

  return useMemo(() => parseOnboardingBundles(stored), [stored]);
}
