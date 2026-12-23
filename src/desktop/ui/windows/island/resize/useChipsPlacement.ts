import { useLayoutEffect, type RefObject } from "react";
import { setIslandOverflowRect } from "../api";

const CHIPS_GAP = 32;

function stageVariable(name: string, fallback: number) {
  const value = Number.parseFloat(document.documentElement.style.getPropertyValue(name));
  return Number.isFinite(value) ? value : fallback;
}

function visibleArea() {
  return {
    left: Math.max(0, stageVariable("--island-work-left", 0)),
    right: Math.min(window.innerWidth, stageVariable("--island-work-right", window.innerWidth)),
    top: Math.max(0, stageVariable("--island-work-top", 0)),
    bottom: Math.min(window.innerHeight, stageVariable("--island-work-bottom", window.innerHeight)),
  };
}

function place(root: HTMLElement, chips: HTMLElement) {
  const area = visibleArea();
  const bar = root.getBoundingClientRect();
  const { width, height } = chips.getBoundingClientRect();
  const room = CHIPS_GAP + height;
  const noRoomBelow = document.documentElement.dataset.islandEdge === "bottom" || bar.bottom + room > area.bottom;
  const above = noRoomBelow && bar.top - room >= area.top;
  root.dataset.chips = above ? "above" : "below";
  const left = bar.left + bar.width / 2 - width / 2;
  const shift = Math.max(area.left - left, Math.min(0, area.right - width - left));
  chips.style.setProperty("--chips-shift", `${shift}px`);
}

export function useChipsPlacement(rootRef: RefObject<HTMLDivElement | null>, chipsRef: RefObject<HTMLDivElement | null>, active: boolean) {
  useLayoutEffect(() => {
    const root = rootRef.current;
    const chips = chipsRef.current;
    if (!active || !root || !chips) return;
    let frame = 0;
    let sent = "";
    const follow = () => {
      frame = 0;
      place(root, chips);
      const { x, y, width, height } = chips.getBoundingClientRect();
      const next = `${x},${y},${width},${height}`;
      if (next === sent) return;
      sent = next;
      void setIslandOverflowRect({ x, y, width, height }).catch(() => undefined);
      schedule();
    };
    const schedule = () => {
      if (frame === 0) frame = requestAnimationFrame(follow);
    };
    follow();
    const sizes = new ResizeObserver(schedule);
    sizes.observe(root);
    sizes.observe(chips);
    const stage = new MutationObserver(schedule);
    stage.observe(document.documentElement, { attributes: true });
    const island = root.parentElement;
    island?.addEventListener("transitionend", schedule);
    window.addEventListener("resize", schedule);
    return () => {
      cancelAnimationFrame(frame);
      sizes.disconnect();
      stage.disconnect();
      island?.removeEventListener("transitionend", schedule);
      window.removeEventListener("resize", schedule);
      delete root.dataset.chips;
      void setIslandOverflowRect(null).catch(() => undefined);
    };
  }, [active, chipsRef, rootRef]);
}
