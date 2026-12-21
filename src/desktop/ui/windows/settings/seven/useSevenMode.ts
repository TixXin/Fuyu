import { useLayoutEffect, useState, type RefObject } from "react";
import { sevenModeFor, type SevenMode } from "./sevenMode";

export type { SevenMode };

export function useSevenMode(root: RefObject<HTMLElement | null>): SevenMode {
  const [mode, setMode] = useState<SevenMode>("wide");
  useLayoutEffect(() => {
    const element = root.current;
    if (!element) return;
    const measure = () => setMode(sevenModeFor(element.getBoundingClientRect().width));
    measure();
    if (typeof ResizeObserver === "undefined") return;
    const observer = new ResizeObserver(measure);
    observer.observe(element);
    return () => observer.disconnect();
  }, [root]);
  return mode;
}
