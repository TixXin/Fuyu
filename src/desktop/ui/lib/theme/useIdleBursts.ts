import { useEffect, type RefObject } from "react";
import { usePageHidden } from "../usePageHidden";
import { scheduleIdleBursts, type BurstAnimatable, type IdleBurst } from "./idleBursts";
import { useReducedMotion } from "./useReducedMotion";

function readAnimations(root: Element): readonly BurstAnimatable[] {
  return root.getAnimations({ subtree: true }) as unknown as BurstAnimatable[];
}

function rebuildAnimations(root: HTMLElement | SVGElement): readonly BurstAnimatable[] {
  for (const node of root.querySelectorAll<HTMLElement | SVGElement>("*")) {
    if (node.getAnimations().some((anim) => anim.playState === "running")) continue;
    node.style.animationName = "none";
    void node.getAnimations();
    node.style.removeProperty("animation-name");
  }
  return readAnimations(root);
}

export function useIdleBursts(ref: RefObject<HTMLElement | SVGElement | null>, bursts: readonly IdleBurst[], paused: boolean): void {
  const hidden = usePageHidden();
  const reducedMotion = useReducedMotion();
  const inactive = paused || hidden || reducedMotion;
  useEffect(() => {
    const root = ref.current;
    if (!root || inactive || bursts.length === 0) return;
    return scheduleIdleBursts({ bursts, paused: false, getAnimations: () => readAnimations(root), onMissing: () => rebuildAnimations(root) });
  }, [ref, bursts, inactive]);
}
