import { useEffect, useRef, type RefObject } from "react";
import { usePageHidden } from "../usePageHidden";
import { scheduleIdleBursts, type BurstAnimatable, type IdleBurst } from "./idleBursts";
import { releaseAnimation } from "./releaseAnimation";
import { useReducedMotion } from "./useReducedMotion";

function readAnimations(root: Element, seen: Set<Animation>): readonly BurstAnimatable[] {
  const animations = root.getAnimations({ subtree: true });
  for (const animation of animations) seen.add(animation);
  return animations as unknown as BurstAnimatable[];
}

function releaseDropped(root: Element, seen: Set<Animation>) {
  for (const animation of seen) {
    if (root.isConnected && animation.playState !== "idle") continue;
    releaseAnimation(animation);
    seen.delete(animation);
  }
}

function rebuildAnimations(root: HTMLElement | SVGElement, seen: Set<Animation>): readonly BurstAnimatable[] {
  for (const node of root.querySelectorAll<HTMLElement | SVGElement>("*")) {
    const own = node.getAnimations();
    for (const animation of own) seen.add(animation);
    if (own.some((anim) => anim.playState === "running")) continue;
    node.style.animationName = "none";
    void node.getAnimations();
    node.style.removeProperty("animation-name");
  }
  releaseDropped(root, seen);
  return readAnimations(root, seen);
}

export function useIdleBursts(ref: RefObject<HTMLElement | SVGElement | null>, bursts: readonly IdleBurst[], paused: boolean): void {
  const hidden = usePageHidden();
  const reducedMotion = useReducedMotion();
  const inactive = paused || hidden || reducedMotion;
  const seen = useRef(new Set<Animation>());
  useEffect(() => {
    const root = ref.current;
    if (!root || inactive || bursts.length === 0) return;
    const read = seen.current;
    const stop = scheduleIdleBursts({ bursts, paused: false, getAnimations: () => readAnimations(root, read), onMissing: () => rebuildAnimations(root, read) });
    return () => {
      stop();
      releaseDropped(root, read);
    };
  }, [ref, bursts, inactive]);
  useEffect(() => {
    const root = ref.current;
    const read = seen.current;
    return () => {
      if (root) releaseDropped(root, read);
    };
  }, [ref]);
}
