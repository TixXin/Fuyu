import { useCallback, useRef, useState } from "react";
import { getTrayShortcutProvider } from "../../features/plugin-kernel/trayRegistry";
import { loadSettings as loadTranslationSettings } from "../../lib/ai-services/storage";
import type { TrayMenuShortcuts } from "./types";

function localShortcuts(clipboard: string | null): TrayMenuShortcuts {
  return {
    screenshot: getTrayShortcutProvider("screenshot")?.readSync?.() ?? null,
    translate: loadTranslationSettings().shortcut || null,
    clipboard,
  };
}

export function useTrayShortcuts() {
  const [shortcuts, setShortcuts] = useState<TrayMenuShortcuts>(() => localShortcuts(null));
  const clipboard = useRef<{ shortcut: string | null; at: number } | null>(null);

  const refresh = useCallback(async () => {
    const provider = getTrayShortcutProvider("clipboard");
    const cached = clipboard.current;
    const ttl = provider?.cacheMs ?? 0;
    if (provider?.readAsync && (!cached || Date.now() - cached.at > ttl)) {
      try {
        clipboard.current = { shortcut: await provider.readAsync(), at: Date.now() };
      } catch (error) {
        console.error("Failed to read the clipboard shortcut for the tray card", error);
      }
    }
    setShortcuts(localShortcuts(clipboard.current?.shortcut ?? null));
  }, []);

  return { shortcuts, refresh };
}
