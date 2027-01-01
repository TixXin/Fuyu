import { useEffect, useRef, useState } from "react";
import { listenIslandHover } from "./api";

const INDICATOR_RETRACT_DELAY_MS = 260;

export function useIndicatorSlim({
  watchHover,
  enabled,
  activeContent,
}: {
  watchHover: boolean;
  enabled: boolean;
  activeContent: boolean;
}): boolean {
  const [hovered, setHovered] = useState(false);
  const timerRef = useRef<number | undefined>(undefined);

  useEffect(() => {
    if (!watchHover) {
      window.clearTimeout(timerRef.current);
      timerRef.current = undefined;
      setHovered(false);
      return;
    }
    let cancelled = false;
    let unlisten: (() => void) | null = null;
    void listenIslandHover((inside) => {
      window.clearTimeout(timerRef.current);
      timerRef.current = undefined;
      if (inside) {
        setHovered(true);
      } else {
        timerRef.current = window.setTimeout(() => {
          timerRef.current = undefined;
          setHovered(false);
        }, INDICATOR_RETRACT_DELAY_MS);
      }
    })
      .then((stop) => {
        if (cancelled) stop();
        else unlisten = stop;
      })
      .catch(() => {});
    return () => {
      cancelled = true;
      unlisten?.();
      window.clearTimeout(timerRef.current);
      timerRef.current = undefined;
    };
  }, [watchHover]);

  return enabled && !hovered && !activeContent;
}
