import { useEffect, useLayoutEffect, useRef } from "react";
import { islandIsForeground, listenIslandFocus, listenIslandHover } from "./api";
import { isIslandHeld } from "./islandHold";

const WATCH_MS = 250;

export function useCollapseOnBlur(expanded: boolean, onCollapse: () => void, keepWhileHovered = false) {
  const onCollapseRef = useRef(onCollapse);
  useLayoutEffect(() => {
    onCollapseRef.current = onCollapse;
  });
  const hoveredRef = useRef(false);

  useEffect(() => {
    if (!keepWhileHovered) return;
    let cancelled = false;
    let unlisten: (() => void) | undefined;
    void listenIslandHover((inside) => {
      hoveredRef.current = inside;
    })
      .then((stop) => {
        if (cancelled) stop();
        else unlisten = stop;
      })
      .catch((error: unknown) => console.error("Failed to listen for island hover changes", error));
    return () => {
      cancelled = true;
      hoveredRef.current = false;
      unlisten?.();
    };
  }, [keepWhileHovered]);

  useEffect(() => {
    if (!expanded) return;
    let cancelled = false;
    let timer: number | undefined;
    let unlisten: (() => void) | undefined;
    let generation = 0;
    const check = (asked: number) => {
      void islandIsForeground()
        .catch(() => false)
        .then((inFront) => {
          if (cancelled || asked !== generation) return;
          if (inFront || isIslandHeld() || hoveredRef.current) timer = window.setTimeout(() => check(asked), WATCH_MS);
          else onCollapseRef.current();
        });
    };
    void listenIslandFocus((focused) => {
      generation += 1;
      window.clearTimeout(timer);
      if (!focused) check(generation);
    })
      .then((stop) => {
        if (cancelled) stop();
        else unlisten = stop;
      })
      .catch((error: unknown) => console.error("Failed to listen for island focus changes", error));
    return () => {
      cancelled = true;
      window.clearTimeout(timer);
      unlisten?.();
    };
  }, [expanded]);
}
