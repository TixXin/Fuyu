import { useCallback, useEffect, useState } from "react";
import { withoutOwnWriteTracking } from "../../lib/settings-backup/storage";
import {
  listenDesktopWidgetsSettingsChanged,
  loadDesktopWidgetsSettingsFromHost,
  saveDesktopWidgetsSettingsToHost,
} from "./api";
import { createDesktopWidgetsStorageSync } from "./storageSync.ts";
import { DESKTOP_WIDGETS_STORAGE_KEY, type DesktopWidgetsSettings } from "./types.ts";

const CHANGE_EVENT = "fuyu-desktop-widgets-changed";
const STORAGE_ERROR_EVENT = "fuyu-desktop-widgets-storage-error";
const WINDOW_SOURCE_ID = `dw-${Date.now().toString(36)}-${Math.random().toString(36).slice(2, 8)}`;

function hasTauriIpc(): boolean {
  return typeof window !== "undefined" && "__TAURI_INTERNALS__" in window;
}

const sync = createDesktopWidgetsStorageSync({
  sourceId: WINDOW_SOURCE_ID,
  hasHost: hasTauriIpc,
  readLocal: () => (typeof window !== "undefined" ? window.localStorage.getItem(DESKTOP_WIDGETS_STORAGE_KEY) : null),
  writeLocal: (raw) => {
    if (typeof window === "undefined") return;
    withoutOwnWriteTracking(() => {
      window.localStorage.setItem(DESKTOP_WIDGETS_STORAGE_KEY, raw);
    });
  },
  loadHost: loadDesktopWidgetsSettingsFromHost,
  saveHost: saveDesktopWidgetsSettingsToHost,
  onChange: (settings) => {
    if (typeof window !== "undefined") {
      window.dispatchEvent(new CustomEvent<DesktopWidgetsSettings>(CHANGE_EVENT, { detail: settings }));
    }
  },
  onError: (kind, error) => {
    if (kind === "conflict") {
      console.warn("[desktop-widgets] stale canvas write discarded due to concurrent update", error);
    } else {
      console.error(`[desktop-widgets] storage sync error (${kind})`, error);
    }
    if (typeof window !== "undefined") {
      window.dispatchEvent(new CustomEvent(STORAGE_ERROR_EVENT, { detail: { kind, error } }));
    }
  },
});

if (typeof window !== "undefined") {
  window.addEventListener("pagehide", () => {
    void sync.flush();
  });
  document.addEventListener("visibilitychange", () => {
    if (document.hidden) void sync.flush();
  });
}

export function loadDesktopWidgetsSettings(): DesktopWidgetsSettings {
  return sync.load();
}

export function saveDesktopWidgetsSettings(next: DesktopWidgetsSettings): DesktopWidgetsSettings {
  return sync.save(next);
}

export function subscribeDesktopWidgetsSettings(listener: (settings: DesktopWidgetsSettings) => void): () => void {
  let active = true;
  let stopHost: (() => void) | null = null;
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
    void listenDesktopWidgetsSettingsChanged((payload) => {
      if (active) sync.onIncoming(payload);
    })
      .then((unlisten) => {
        if (active) stopHost = unlisten;
        else unlisten();
      })
      .catch((error: unknown) => {
        console.error("[desktop-widgets] failed to listen for settings changes", error);
      });
    void sync.hydrate();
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

  useEffect(() => {
    const stop = subscribeDesktopWidgetsSettings(setSettings);
    setSettings((current) => {
      const latest = loadDesktopWidgetsSettings();
      return JSON.stringify(latest) === JSON.stringify(current) ? current : latest;
    });
    return stop;
  }, []);

  const save = useCallback((next: DesktopWidgetsSettings | ((current: DesktopWidgetsSettings) => DesktopWidgetsSettings)) => {
    const resolved = typeof next === "function" ? next(loadDesktopWidgetsSettings()) : next;
    const saved = saveDesktopWidgetsSettings(resolved);
    setSettings(saved);
    return saved;
  }, []);

  return { settings, save };
}
