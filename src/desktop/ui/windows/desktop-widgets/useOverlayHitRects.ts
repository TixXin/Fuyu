import { useEffect, useLayoutEffect, useRef, type RefObject } from "react";
import { HIT_OVERLAY_ATTRIBUTES, HIT_OVERLAY_SELECTOR } from "./overlayHitRects.ts";

export function useOverlayHitRects(rootRef: RefObject<HTMLElement | null>, report: () => void) {
  const latest = useRef(report);
  useLayoutEffect(() => {
    latest.current = report;
  }, [report]);

  useEffect(() => {
    const root = rootRef.current;
    if (!root || typeof MutationObserver !== "function") return undefined;
    let frame = 0;
    let hadOverlay = Boolean(root.querySelector(HIT_OVERLAY_SELECTOR));
    const flush = () => {
      frame = 0;
      const hasOverlay = Boolean(root.querySelector(HIT_OVERLAY_SELECTOR));
      if (!hasOverlay && !hadOverlay) return;
      hadOverlay = hasOverlay;
      latest.current();
    };
    const observer = new MutationObserver(() => {
      if (frame === 0) frame = window.requestAnimationFrame(flush);
    });
    observer.observe(root, { childList: true, subtree: true, attributes: true, attributeFilter: HIT_OVERLAY_ATTRIBUTES });
    return () => {
      observer.disconnect();
      if (frame !== 0) window.cancelAnimationFrame(frame);
    };
  }, [rootRef]);
}
