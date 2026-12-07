export type StorageLike = Pick<Storage, "getItem" | "setItem" | "removeItem">;

export const BUILTINS_OFF_TIMERS_KEY = "fuyu-timers";
export const BUILTINS_OFF_TIMERS_MIGRATED_KEY = "fuyu-timers-migrated-v1";

export function needsBuiltinsOffTimerSeed(pass: "baseline" | "feature", featureId?: string): boolean {
  return pass === "baseline" || featureId === "timer";
}

export function prepareBuiltinsOffStorage(
  storage: StorageLike,
  keys: readonly string[],
  localeKey: string,
): Map<string, string> {
  const original = new Map<string, string>();
  for (const key of keys) {
    if (!key.startsWith("fuyu-")) continue;
    const value = storage.getItem(key);
    if (value !== null) original.set(key, value);
  }
  for (const key of keys) {
    if (key.startsWith("fuyu-")) storage.removeItem(key);
  }
  storage.setItem(localeKey, "zh-CN");
  storage.setItem("fuyu-save-directory", "");
  storage.setItem("fuyu-qq-notification-access-requested", "true");
  return original;
}

export function restoreBuiltinsOffStorage(storage: StorageLike, keys: readonly string[], original: ReadonlyMap<string, string>): void {
  for (const key of keys) {
    if (key.startsWith("fuyu-") && !original.has(key)) storage.removeItem(key);
  }
  for (const [key, value] of original) storage.setItem(key, value);
}

export async function withBuiltinsOffPassStorage<T>(
  storage: StorageLike,
  pass: "baseline" | "feature",
  featureId: string | undefined,
  run: () => Promise<T>,
  now = Date.now(),
): Promise<T> {
  if (!needsBuiltinsOffTimerSeed(pass, featureId)) {
    storage.removeItem(BUILTINS_OFF_TIMERS_KEY);
    storage.removeItem(BUILTINS_OFF_TIMERS_MIGRATED_KEY);
    return run();
  }
  storage.setItem(
    BUILTINS_OFF_TIMERS_KEY,
    JSON.stringify([{ id: "lab-countdown", kind: "countdown", durationMs: 3_600_000, elapsedMs: 0, runningSince: now, alerted: false }]),
  );
  storage.removeItem(BUILTINS_OFF_TIMERS_MIGRATED_KEY);
  try {
    return await run();
  } finally {
    storage.removeItem(BUILTINS_OFF_TIMERS_KEY);
    storage.removeItem(BUILTINS_OFF_TIMERS_MIGRATED_KEY);
  }
}
