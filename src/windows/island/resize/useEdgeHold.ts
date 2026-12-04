import { useEffect, useLayoutEffect, useRef, type RefObject } from "react";
import { getResizeState } from "./session.ts";
import { zoneAt } from "./zones.ts";

export const EDGE_HOLD_MS = 250;
const SLOP_PX = 4;

export function useEdgeHold(rootRef: RefObject<HTMLDivElement | null>, active: boolean, onHold: (widthSign: -1 | 1) => void) {
  const latest = useRef(onHold);
  useLayoutEffect(() => {
    latest.current = onHold;
  });

  useEffect(() => {
    if (!active) return;
    let timer = 0;
    let from: { x: number; y: number; pointer: number } | null = null;
    let swallowClick = false;
    const cancel = () => {
      window.clearTimeout(timer);
      from = null;
    };
    const down = (event: PointerEvent) => {
      swallowClick = false;
      cancel();
      const host = rootRef.current;
      if (!host || event.button !== 0 || getResizeState().drag) return;
      const rect = host.getBoundingClientRect();
      const edge = zoneAt(event.clientX - rect.left, event.clientY - rect.top, rect.width, rect.height, false, false).edge;
      if (edge !== "l" && edge !== "r") return;
      const pointerId = event.pointerId;
      from = { x: event.clientX, y: event.clientY, pointer: pointerId };
      timer = window.setTimeout(() => {
        from = null;
        swallowClick = true;
        window.dispatchEvent(new PointerEvent("pointercancel", { pointerId }));
        latest.current(edge === "l" ? -1 : 1);
      }, EDGE_HOLD_MS);
    };
    const move = (event: PointerEvent) => {
      if (from && event.pointerId === from.pointer && Math.hypot(event.clientX - from.x, event.clientY - from.y) > SLOP_PX) cancel();
    };
    const click = (event: MouseEvent) => {
      if (!swallowClick || event.detail === 0) return;
      swallowClick = false;
      event.preventDefault();
      event.stopPropagation();
    };
    window.addEventListener("pointerdown", down, true);
    window.addEventListener("pointermove", move, true);
    window.addEventListener("pointerup", cancel, true);
    window.addEventListener("click", click, true);
    window.addEventListener("blur", cancel);
    return () => {
      cancel();
      window.removeEventListener("pointerdown", down, true);
      window.removeEventListener("pointermove", move, true);
      window.removeEventListener("pointerup", cancel, true);
      window.removeEventListener("click", click, true);
      window.removeEventListener("blur", cancel);
    };
  }, [active, rootRef]);
}
