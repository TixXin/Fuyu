import {
  useCallback,
  useLayoutEffect,
  useRef,
  type MouseEvent,
  type PointerEvent as ReactPointerEvent,
} from "react";
import { createIslandBackStack } from "../../lib/island-back/backStack.ts";
import { createOverlayDismissTracker, hasOpenOverlay, isBlankClick, runBlankClick } from "./blankClick.ts";
import { createHoverOpenPress } from "./hoverOpenClick.ts";
import { usePanelEditing } from "./custom-panels/panelEditing";

export function useBlankCollapse(isExpanded: boolean, onCollapse: () => void) {
  const editingPanel = usePanelEditing();
  const blankDownRef = useRef<EventTarget | null>(null);
  const hoverPressRef = useRef<ReturnType<typeof createHoverOpenPress> | null>(null);
  if (hoverPressRef.current === null) hoverPressRef.current = createHoverOpenPress();
  const trackerRef = useRef<ReturnType<typeof createOverlayDismissTracker> | null>(null);
  if (trackerRef.current === null) trackerRef.current = createOverlayDismissTracker();
  const backStackRef = useRef<ReturnType<typeof createIslandBackStack> | null>(null);
  if (backStackRef.current === null) backStackRef.current = createIslandBackStack();
  const backStack = backStackRef.current;

  useLayoutEffect(() => {
    const tracker = trackerRef.current!;
    const hoverPress = hoverPressRef.current!;
    tracker.reset();
    hoverPress.reset();
    if (!isExpanded) {
      blankDownRef.current = null;
      return;
    }
    const onPointerDown = (event: PointerEvent) => {
      tracker.pointerDown(event.button, hasOpenOverlay());
      hoverPress.pressed(event.button === 0 ? performance.now() : null);
    };
    const onClick = (event: globalThis.MouseEvent) => {
      tracker.click(event.detail);
    };
    const reset = () => {
      tracker.reset();
      hoverPress.reset();
    };
    window.addEventListener("pointerdown", onPointerDown, true);
    window.addEventListener("click", onClick, true);
    window.addEventListener("pointercancel", reset, true);
    window.addEventListener("blur", reset);
    return () => {
      tracker.reset();
      window.removeEventListener("pointerdown", onPointerDown, true);
      window.removeEventListener("click", onClick, true);
      window.removeEventListener("pointercancel", reset, true);
      window.removeEventListener("blur", reset);
    };
  }, [isExpanded]);

  const onPointerBlankClick = useCallback(() => {
    if (hoverPressRef.current!.blankClickConfirmsOpen()) return;
    runBlankClick(trackerRef.current!.dismissedOverlay(), backStack.stepBack, onCollapse);
  }, [backStack, onCollapse]);

  const onPanelPointerDown = useCallback((event: ReactPointerEvent<HTMLDivElement>) => {
    blankDownRef.current = event.button === 0 ? event.target : null;
  }, []);

  const onPanelClick = useCallback(
    (event: MouseEvent<HTMLDivElement>) => {
      const down = blankDownRef.current;
      blankDownRef.current = null;
      if (!isExpanded || editingPanel !== null || down !== event.target || trackerRef.current!.dismissedOverlay()) return;
      if (isBlankClick(event.target, event.currentTarget, event.clientX, event.clientY)) onPointerBlankClick();
    },
    [editingPanel, isExpanded, onPointerBlankClick],
  );

  return { backStack, onPointerBlankClick, onPanelPointerDown, onPanelClick };
}
