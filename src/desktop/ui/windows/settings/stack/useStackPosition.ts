import { useEffect, type RefObject } from "react";

const TAKE_OVER = ["wheel", "touchmove", "pointerdown", "keydown"] as const;

export function useStackPosition({ page, further, pages, rowFound, section, scroller }: {
  page: string;
  further: boolean;
  pages: string;
  rowFound: boolean;
  section: RefObject<HTMLElement | null>;
  scroller: RefObject<HTMLElement | null>;
}) {
  useEffect(() => {
    const box = scroller.current;
    if (!box) return;
    const target = further ? section.current : null;
    if (!target) {
      box.scrollTop = 0;
      return;
    }
    const offset = () => target.getBoundingClientRect().top - box.getBoundingClientRect().top;
    box.scrollTop += offset();
    const stack = target.parentElement;
    if (rowFound || !stack) return;
    let reached = Math.abs(offset()) <= 1;
    let placed = box.scrollTop;
    const grown = new ResizeObserver(() => {
      if (reached && Math.abs(box.scrollTop - placed) > 1 && Math.abs(offset()) > 1) {
        grown.disconnect();
        return;
      }
      box.scrollTop += offset();
      reached = Math.abs(offset()) <= 1;
      placed = box.scrollTop;
    });
    const stop = () => grown.disconnect();
    grown.observe(stack);
    for (const type of TAKE_OVER) window.addEventListener(type, stop, { capture: true, passive: true });
    return () => {
      stop();
      for (const type of TAKE_OVER) window.removeEventListener(type, stop, { capture: true });
    };
  }, [page, further, pages, rowFound, section, scroller]);
}
