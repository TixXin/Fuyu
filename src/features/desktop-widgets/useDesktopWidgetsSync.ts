import { useEffect, useMemo, useRef } from "react";
import { setDesktopWidgetsEnabled } from "./api";
import { requestedMonitorKeys } from "./layout";
import { useDesktopWidgetsSettings } from "./storage";

export function useDesktopWidgetsSync() {
  const { settings } = useDesktopWidgetsSettings();
  const shouldOpen = settings.enabled && settings.widgets.length > 0;
  const monitorKey = settings.monitorKey;
  const monitorKeys = useMemo(() => requestedMonitorKeys(settings), [settings]);
  const signature = `${shouldOpen}:${monitorKey ?? ""}:${monitorKeys.join("|")}`;
  const lastRef = useRef<string | null>(null);

  useEffect(() => {
    const previous = lastRef.current;
    if (previous === signature) return;
    if (!previous && !shouldOpen) {
      lastRef.current = signature;
      return;
    }
    lastRef.current = signature;
    void setDesktopWidgetsEnabled(shouldOpen, monitorKey, monitorKeys).catch((error: unknown) => {
      console.error("Failed to sync desktop widgets window", error);
    });
  }, [monitorKey, monitorKeys, shouldOpen, signature]);
}
