import { useLayoutEffect, useRef } from "react";

export const DISMISS_ISLAND_OVERLAYS_EVENT = "fuyu-dismiss-island-overlays";

export function dismissIslandOverlays(target: EventTarget | null = typeof window === "undefined" ? null : window): void {
  target?.dispatchEvent(new Event(DISMISS_ISLAND_OVERLAYS_EVENT));
}

export function subscribeIslandOverlayDismiss(
  onDismiss: () => void,
  target: EventTarget | null = typeof window === "undefined" ? null : window,
): () => void {
  if (!target) return () => {};
  const listener = () => onDismiss();
  target.addEventListener(DISMISS_ISLAND_OVERLAYS_EVENT, listener);
  return () => target.removeEventListener(DISMISS_ISLAND_OVERLAYS_EVENT, listener);
}

export function useIslandOverlayDismiss(active: boolean, onDismiss: () => void): void {
  const handlerRef = useRef(onDismiss);
  handlerRef.current = onDismiss;

  useLayoutEffect(() => {
    if (!active) return;
    return subscribeIslandOverlayDismiss(() => handlerRef.current());
  }, [active]);
}
