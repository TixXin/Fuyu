import { useLayoutEffect, useState, type RefObject } from "react";
import { columnsModeFor, type ColumnsMode } from "./columnsMode";

export function useColumnsMode(root: RefObject<HTMLElement | null>): ColumnsMode {
  const [mode, setMode] = useState<ColumnsMode>("wide");
  useLayoutEffect(() => {
    const element = root.current;
    if (!element) return;
    const measure = () => setMode(columnsModeFor(element.getBoundingClientRect().width));
    measure();
    if (typeof ResizeObserver === "undefined") return;
    const observer = new ResizeObserver(measure);
    observer.observe(element);
    return () => observer.disconnect();
  }, [root]);
  return mode;
}
