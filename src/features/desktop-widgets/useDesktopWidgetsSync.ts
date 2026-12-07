import { useEffect, useRef } from "react";
import { setDesktopWidgetsEnabled } from "./api";
import { useDesktopWidgetsSettings } from "./storage";

export function useDesktopWidgetsSync() {
  const { settings } = useDesktopWidgetsSettings();
  const shouldOpen = settings.enabled && settings.widgets.length > 0;
  const monitorKey = settings.monitorKey;
  const lastRef = useRef<{ open: boolean; monitorKey: string | null } | null>(null);

  useEffect(() => {
    const previous = lastRef.current;
    if (previous && previous.open === shouldOpen && previous.monitorKey === monitorKey) return;
    if (!previous && !shouldOpen) {
      lastRef.current = { open: false, monitorKey };
      return;
    }
    lastRef.current = { open: shouldOpen, monitorKey };
    void setDesktopWidgetsEnabled(shouldOpen, monitorKey).catch((error: unknown) => {
      console.error("Failed to sync desktop widgets window", error);
    });
  }, [monitorKey, shouldOpen]);
}
