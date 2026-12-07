import { useLayoutEffect, useRef } from "react";

export const DISMISS_ISLAND_OVERLAYS_EVENT = "fuyu-dismiss-island-overlays";
export const HIDE_TOOLTIP_EVENT = "fuyu-hide-tooltip";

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

function deepestActiveElement(doc: Document | null): Element | null {
  let current: Element | null = doc?.activeElement ?? null;
  for (let depth = 0; depth < 8 && current; depth += 1) {
    const shadow = (current as Element & { shadowRoot?: ShadowRoot | null }).shadowRoot;
    const nested = shadow?.activeElement ?? null;
    if (!nested || nested === current) break;
    current = nested;
  }
  return current;
}

function isInsideSelector(element: Element, containerSelector: string): boolean {
  let node: Element | null = element;
  for (let depth = 0; depth < 8 && node; depth += 1) {
    if (typeof node.closest === "function" && node.closest(containerSelector)) return true;
    const root: Node | null = typeof node.getRootNode === "function" ? node.getRootNode() : null;
    const host: Element | null = root && "host" in root ? (root as ShadowRoot).host : null;
    node = host instanceof Element ? host : null;
  }
  return false;
}

export type CollapseOverlayDismissOptions = {
  containerSelector?: string;
  target?: EventTarget | null;
  doc?: Document | null;
  onNativeDismiss?: () => void;
};

export function dismissIslandSurfaceOverlays(options: CollapseOverlayDismissOptions = {}): void {
  const target = options.target === undefined ? (typeof window === "undefined" ? null : window) : options.target;
  const doc = options.doc === undefined ? (typeof document === "undefined" ? null : document) : options.doc;
  dismissIslandOverlays(target);
  target?.dispatchEvent(new Event(HIDE_TOOLTIP_EVENT));
  if (options.containerSelector && typeof HTMLSelectElement !== "undefined") {
    const active = deepestActiveElement(doc);
    if (active instanceof HTMLSelectElement && isInsideSelector(active, options.containerSelector)) {
      active.blur();
    }
  }
  options.onNativeDismiss?.();
}

export function useCollapseOverlayDismiss(active: boolean, options: CollapseOverlayDismissOptions = {}): void {
  const wasActiveRef = useRef(active);
  const optionsRef = useRef(options);
  optionsRef.current = options;

  useLayoutEffect(() => {
    const wasActive = wasActiveRef.current;
    wasActiveRef.current = active;
    if (!wasActive || active) return;
    dismissIslandSurfaceOverlays(optionsRef.current);
  }, [active]);
}
