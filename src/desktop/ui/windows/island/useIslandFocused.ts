import { useEffect, useState } from "react";
import { islandIsForeground, listenIslandFocus } from "./api";

export function useIslandFocused(expanded: boolean) {
  const [focused, setFocused] = useState(false);

  useEffect(() => {
    if (!expanded) {
      setFocused(false);
      return;
    }
    let cancelled = false;
    let stop: (() => void) | undefined;
    void islandIsForeground()
      .then((inFront) => {
        if (!cancelled && inFront) setFocused(true);
      })
      .catch(() => undefined);
    void listenIslandFocus((next) => {
      if (!cancelled) setFocused(next);
    })
      .then((unlisten) => {
        if (cancelled) unlisten();
        else stop = unlisten;
      })
      .catch((error: unknown) => console.error("Failed to listen for island focus changes", error));
    return () => {
      cancelled = true;
      stop?.();
    };
  }, [expanded]);

  return focused;
}
