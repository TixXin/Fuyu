import { useCallback, useEffect, useState } from "react";
import {
  loadOfficialResetSettings,
  OFFICIAL_RESET_SETTINGS_EVENT,
  OFFICIAL_RESET_STORAGE_KEY,
  saveOfficialResetSettings,
  type OfficialResetSettings,
} from "./storage";

export function useOfficialResetSettings() {
  const [settings, setSettingsState] = useState<OfficialResetSettings>(loadOfficialResetSettings);

  const setSettings = useCallback((next: OfficialResetSettings | ((current: OfficialResetSettings) => OfficialResetSettings)) => {
    setSettingsState((current) => {
      const resolved = typeof next === "function" ? next(current) : next;
      saveOfficialResetSettings(resolved);
      window.dispatchEvent(new Event(OFFICIAL_RESET_SETTINGS_EVENT));
      return resolved;
    });
  }, []);

  useEffect(() => {
    const syncStorage = (event: StorageEvent) => {
      if (event.key === OFFICIAL_RESET_STORAGE_KEY) setSettingsState(loadOfficialResetSettings());
    };
    const syncLocal = () => setSettingsState(loadOfficialResetSettings());
    window.addEventListener("storage", syncStorage);
    window.addEventListener(OFFICIAL_RESET_SETTINGS_EVENT, syncLocal);
    return () => {
      window.removeEventListener("storage", syncStorage);
      window.removeEventListener(OFFICIAL_RESET_SETTINGS_EVENT, syncLocal);
    };
  }, []);

  return [settings, setSettings] as const;
}
