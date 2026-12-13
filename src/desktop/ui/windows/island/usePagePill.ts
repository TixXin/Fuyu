import { useCallback, useEffect, useRef, type RefObject } from "react";
import { layoutZoom } from "../../lib/layoutZoom";

const ACTIVE = ".dot-button--active, .island__agent-button--active, .island-message-button--active, .island-translate-button--active, .island__header-more--active";

export function usePagePill(headerRef: RefObject<HTMLElement | null>, scrollRef: RefObject<HTMLElement | null>, key: string) {
  const pillRef = useRef<HTMLSpanElement>(null);
  const lastLeft = useRef<number | null>(null);

  const place = useCallback((instant: boolean) => {
    const header = headerRef.current;
    const pill = pillRef.current;
    if (!header || !pill) return;
    const active = header.querySelector<HTMLElement>(ACTIVE);
    if (!active) {
      pill.dataset.shown = "false";
      lastLeft.current = null;
      return;
    }
    const box = header.getBoundingClientRect();
    const rect = active.getBoundingClientRect();
    const zoom = layoutZoom(header, box);
    const left = (rect.left - box.left) / zoom;
    const fresh = lastLeft.current === null || pill.dataset.shown !== "true";
    pill.dataset.instant = instant || fresh ? "true" : "false";
    if (!instant && !fresh && lastLeft.current !== null && left !== lastLeft.current) {
      pill.dataset.dir = left > lastLeft.current ? "forward" : "back";
    }
    pill.style.left = `${left}px`;
    pill.style.right = `${(box.right - rect.right) / zoom}px`;
    pill.style.top = `${(rect.top - box.top) / zoom}px`;
    pill.style.height = `${rect.height / zoom}px`;
    pill.dataset.shown = "true";
    lastLeft.current = left;
  }, [headerRef]);

  useEffect(() => {
    const frame = requestAnimationFrame(() => place(false));
    return () => cancelAnimationFrame(frame);
  }, [place, key]);

  useEffect(() => {
    const header = headerRef.current;
    const row = scrollRef.current;
    if (!header) return;
    const follow = () => place(true);
    const observer = new ResizeObserver(follow);
    observer.observe(header);
    row?.addEventListener("scroll", follow, { passive: true });
    return () => {
      observer.disconnect();
      row?.removeEventListener("scroll", follow);
    };
  }, [headerRef, scrollRef, place]);

  return pillRef;
}
