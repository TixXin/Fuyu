import { useCallback, useEffect, useState } from "react";
import { readJson, writeJson } from "../../lib/storage";
import { CLOCK_PREFS_EVENT, CLOCK_PREFS_KEY, normalizeClockPrefs, type ClockPrefs } from "./clockPrefs";

export function readClockPrefs(): ClockPrefs {
  return normalizeClockPrefs(readJson(CLOCK_PREFS_KEY));
}

export function writeClockPrefs(prefs: ClockPrefs): void {
  writeJson(CLOCK_PREFS_KEY, prefs);
  window.dispatchEvent(new Event(CLOCK_PREFS_EVENT));
}

export function useClockPrefs(): [ClockPrefs, (next: ClockPrefs) => void] {
  const [prefs, setPrefs] = useState<ClockPrefs>(readClockPrefs);

  useEffect(() => {
    const sync = () => setPrefs(readClockPrefs());
    const onStorage = (event: StorageEvent) => {
      if (event.key === null || event.key === CLOCK_PREFS_KEY) sync();
    };
    window.addEventListener("storage", onStorage);
    window.addEventListener(CLOCK_PREFS_EVENT, sync);
    return () => {
      window.removeEventListener("storage", onStorage);
      window.removeEventListener(CLOCK_PREFS_EVENT, sync);
    };
  }, []);

  const update = useCallback((next: ClockPrefs) => {
    const normalized = normalizeClockPrefs(next);
    setPrefs(normalized);
    writeClockPrefs(normalized);
  }, []);

  return [prefs, update];
}
