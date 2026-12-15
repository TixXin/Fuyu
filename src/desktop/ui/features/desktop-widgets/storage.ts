import { useCallback, useEffect, useState } from "react";
import {
  listenDesktopWidgetsSettingsChanged,
  loadDesktopWidgetsSettingsFromHost,
  saveDesktopWidgetsSettingsToHost,
} from "./api";
import { normalizeDesktopWidgetsSettings, parseDesktopWidgetsSettings } from "./model.ts";
import { DESKTOP_WIDGETS_STORAGE_KEY, type DesktopWidgetsSettings } from "./types.ts";

const CHANGE_EVENT = "fuyu-desktop-widgets-changed";
let localWriteGeneration = 0;

function hasTauriIpc(): boolean {
  return typeof window !== "undefined" && "__TAURI_INTERNALS__" in window;
}

function applyIncomingRaw(raw: string): void {
  if (typeof raw !== "string" || raw.trim() === "") return;
  try {
    if (window.localStorage.getItem(DESKTOP_WIDGETS_STORAGE_KEY) === raw) return;
    window.localStorage.setItem(DESKTOP_WIDGETS_STORAGE_KEY, raw);
  } catch {
    return;
  }
  const parsed = parseDesktopWidgetsSettings(raw);
  window.dispatchEvent(new CustomEvent<DesktopWidgetsSettings>(CHANGE_EVENT, { detail: parsed }));
}

export function loadDesktopWidgetsSettings(): DesktopWidgetsSettings {
  try {
    return parseDesktopWidgetsSettings(window.localStorage.getItem(DESKTOP_WIDGETS_STORAGE_KEY));
  } catch {
    return normalizeDesktopWidgetsSettings(null);
  }
}

export function saveDesktopWidgetsSettings(next: DesktopWidgetsSettings): DesktopWidgetsSettings {
  const normalized = normalizeDesktopWidgetsSettings(next);
  const raw = JSON.stringify(normalized);
  localWriteGeneration += 1;
  try {
    window.localStorage.setItem(DESKTOP_WIDGETS_STORAGE_KEY, raw);
  } catch {
    return normalized;
  }
  window.dispatchEvent(new CustomEvent<DesktopWidgetsSettings>(CHANGE_EVENT, { detail: normalized }));
  if (hasTauriIpc()) {
    void saveDesktopWidgetsSettingsToHost(raw).catch(() => undefined);
  }
  return normalized;
}

export function subscribeDesktopWidgetsSettings(listener: (settings: DesktopWidgetsSettings) => void): () => void {
  let active = true;
  let stopHost: (() => void) | null = null;
  const genAtStart = localWriteGeneration;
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
  if (hasTauriIpc()) {
    void listenDesktopWidgetsSettingsChanged(applyIncomingRaw)
      .then((unlisten) => {
        if (active) stopHost = unlisten;
        else unlisten();
      })
      .catch(() => undefined);
    void loadDesktopWidgetsSettingsFromHost()
      .then((raw) => {
        if (active && localWriteGeneration === genAtStart && typeof raw === "string") {
          applyIncomingRaw(raw);
        }
      })
      .catch(() => undefined);
  }
  return () => {
    active = false;
    stopHost?.();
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
