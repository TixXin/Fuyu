import { useSyncExternalStore } from "react";
import { refreshScheduler } from "../refresh-scheduler/scheduler.ts";

const QUERY = "(prefers-reduced-motion: reduce)";

function systemReducedMotion(): boolean {
  if (typeof window === "undefined" || typeof window.matchMedia !== "function") return false;
  return window.matchMedia(QUERY).matches;
}

export function isReducedMotionActive(): boolean {
  return systemReducedMotion() || refreshScheduler.getPowerSnapshot().effectiveMode === "saver";
}

function subscribe(onChange: () => void): () => void {
  const stopPower = refreshScheduler.subscribePowerSnapshot(onChange);
  if (typeof window === "undefined" || typeof window.matchMedia !== "function") {
    return stopPower;
  }
  const media = window.matchMedia(QUERY);
  media.addEventListener("change", onChange);
  return () => {
    stopPower();
    media.removeEventListener("change", onChange);
  };
}

export function useReducedMotion(): boolean {
  return useSyncExternalStore(subscribe, isReducedMotionActive, () => false);
}
