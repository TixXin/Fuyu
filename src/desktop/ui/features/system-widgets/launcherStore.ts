import { useSyncExternalStore } from "react";
import { createFollowedStore } from "../../lib/followedStore.ts";
import type { LauncherItem } from "./launcherItems.ts";
import { QUICK_LAUNCH_KEY, readLauncher, writeLauncher } from "./storage.ts";

const store = createFollowedStore<LauncherItem[]>(QUICK_LAUNCH_KEY, readLauncher, writeLauncher);

export const currentLauncher = store.current;
export const commitLauncher = store.commit;

export function useLauncher(): LauncherItem[] {
  return useSyncExternalStore(store.subscribe, currentLauncher);
}
