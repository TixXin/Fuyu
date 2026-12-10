import { useCallback, useEffect, useState } from "react";
import { normalizeDesktopWidgetsSettings } from "./layout";
import { DESKTOP_WIDGETS_STORAGE_KEY, type DesktopWidgetsSettings } from "./types";

const CHANGE_EVENT = "fuyu-desktop-widgets-changed";

export function loadDesktopWidgetsSettings(): DesktopWidgetsSettings {
  try {
    const raw = window.localStorage.getItem(DESKTOP_WIDGETS_STORAGE_KEY);
    if (!raw) return normalizeDesktopWidgetsSettings(null);
    return normalizeDesktopWidgetsSettings(JSON.parse(raw));
  } catch {
    return normalizeDesktopWidgetsSettings(null);
  }
}

export function saveDesktopWidgetsSettings(next: DesktopWidgetsSettings): DesktopWidgetsSettings {
  const normalized = normalizeDesktopWidgetsSettings(next);
  try {
    window.localStorage.setItem(DESKTOP_WIDGETS_STORAGE_KEY, JSON.stringify(normalized));
  } catch {
    return normalized;
  }
  window.dispatchEvent(new CustomEvent<DesktopWidgetsSettings>(CHANGE_EVENT, { detail: normalized }));
  return normalized;
}

export function subscribeDesktopWidgetsSettings(listener: (settings: DesktopWidgetsSettings) => void): () => void {
  const onLocal = (event: Event) => {
    const detail = (event as CustomEvent<DesktopWidgetsSettings>).detail;
    listener(detail ?? loadDesktopWidgetsSettings());
  };
  const onStorage = (event: StorageEvent) => {
    if (event.key === null || event.key === DESKTOP_WIDGETS_STORAGE_KEY) {
      listener(loadDesktopWidgetsSettings());
    }
  };
  window.addEventListener(CHANGE_EVENT, onLocal);
  window.addEventListener("storage", onStorage);
  return () => {
    window.removeEventListener(CHANGE_EVENT, onLocal);
    window.removeEventListener("storage", onStorage);
  };
}

export function useDesktopWidgetsSettings() {
  const [settings, setSettings] = useState<DesktopWidgetsSettings>(loadDesktopWidgetsSettings);

  useEffect(() => subscribeDesktopWidgetsSettings(setSettings), []);

  const save = useCallback((next: DesktopWidgetsSettings | ((current: DesktopWidgetsSettings) => DesktopWidgetsSettings)) => {
    const resolved = typeof next === "function" ? next(loadDesktopWidgetsSettings()) : next;
    const saved = saveDesktopWidgetsSettings(resolved);
    setSettings(saved);
    return saved;
  }, []);

  return { settings, save };
}
