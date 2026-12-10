import { createContext, useContext, useLayoutEffect, useRef } from "react";
import type { IslandBackHandler, IslandBackStack } from "./backStack.ts";

export const IslandBackContext = createContext<IslandBackStack | null>(null);

export function isVisibleBackControl(element: HTMLElement | null): boolean {
  if (!element || !element.isConnected || element.closest("[hidden]")) return false;
  return getComputedStyle(element).display !== "none";
}

export function useIslandBack(active: boolean, onBack: IslandBackHandler, depth = 0) {
  const stack = useContext(IslandBackContext);
  const handlerRef = useRef(onBack);
  handlerRef.current = onBack;

  useLayoutEffect(() => {
    if (!stack || !active) return;
    return stack.register(() => handlerRef.current(), depth);
  }, [active, depth, stack]);
}
