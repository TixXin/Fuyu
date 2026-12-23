import { useEffect, useRef, useState } from "react";
import { storedSinceRender } from "../storedState.ts";
import { STORAGE_KEY, loadSettings, saveTranslationSettings, type TranslationSettings } from "./storage.ts";

const CHANGED_HERE = "fuyu-translation-settings-changed";

export function useTranslationSettings() {
  const [settings, setSettings] = useState<TranslationSettings>(loadSettings);
  const atRender = useRef(settings);
  const self = useRef({});

  useEffect(() => {
    const stored = storedSinceRender(settings, atRender.current, loadSettings);
    if (stored) return setSettings(stored);
    saveTranslationSettings(settings);
    window.dispatchEvent(new CustomEvent(CHANGED_HERE, { detail: self.current }));
  }, [settings]);

  useEffect(() => {
    const reload = () => {
      const stored = loadSettings();
      setSettings((current) => (JSON.stringify(current) === JSON.stringify(stored) ? current : stored));
    };
    const syncFromOtherWindow = (event: StorageEvent) => {
      if (event.key === STORAGE_KEY) reload();
    };
    const syncFromThisWindow = (event: Event) => {
      if ((event as CustomEvent).detail !== self.current) reload();
    };
    window.addEventListener("storage", syncFromOtherWindow);
    window.addEventListener(CHANGED_HERE, syncFromThisWindow);
    return () => {
      window.removeEventListener("storage", syncFromOtherWindow);
      window.removeEventListener(CHANGED_HERE, syncFromThisWindow);
    };
  }, []);

  return [settings, setSettings] as const;
}
