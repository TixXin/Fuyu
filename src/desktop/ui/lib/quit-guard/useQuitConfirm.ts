import { useEffect, useState } from "react";
import { listenQuitConfirm } from "./api.ts";

export function useQuitConfirm(enabled = true): boolean {
  const [visible, setVisible] = useState(false);

  useEffect(() => {
    if (!enabled) {
      setVisible(false);
      return;
    }
    let cancelled = false;
    let stop: (() => void) | null = null;
    let hideTimer: number | null = null;
    const clearTimer = () => {
      if (hideTimer !== null) {
        window.clearTimeout(hideTimer);
        hideTimer = null;
      }
    };
    void listenQuitConfirm((durationMs) => {
      if (cancelled) return;
      clearTimer();
      setVisible(true);
      hideTimer = window.setTimeout(() => {
        hideTimer = null;
        setVisible(false);
      }, durationMs);
    })
      .then((unlisten) => {
        if (cancelled) unlisten();
        else stop = unlisten;
      })
      .catch((error: unknown) => console.error("Failed to listen for the quit confirmation", error));
    return () => {
      cancelled = true;
      clearTimer();
      stop?.();
    };
  }, [enabled]);

  return visible;
}
