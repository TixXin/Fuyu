import { useEffect, useRef } from "react";
import { islandWindowVisible, showReadyIsland, takeIslandClickFocus } from "./api";
import { createClickFocusController, expandedByClick, startClickFocus } from "./clickFocus";

function logFocusError(error: unknown) {
  console.error("Failed to focus the island after a click", error);
}

const clickFocusController = createClickFocusController({
  isVisible: islandWindowVisible,
  showReady: showReadyIsland,
  takeFocus: takeIslandClickFocus,
  onError: logFocusError,
});

export function isClickFocusPending(): boolean {
  return clickFocusController.isPending();
}

export function focusIslandOnClick(): Promise<boolean> {
  return clickFocusController.focus();
}

export function useClickFocus(expanded: boolean) {
  const pressedAt = useRef<number | null>(null);
  const wasExpanded = useRef(expanded);

  useEffect(() => {
    const note = () => {
      pressedAt.current = performance.now();
    };
    window.addEventListener("pointerdown", note, true);
    return () => window.removeEventListener("pointerdown", note, true);
  }, []);

  useEffect(() => {
    const collapsedNow = wasExpanded.current && !expanded;
    wasExpanded.current = expanded;
    if (collapsedNow) clickFocusController.cancel();
    if (!expanded || !expandedByClick(pressedAt.current, performance.now())) return;
    const { cancel } = startClickFocus(takeIslandClickFocus, { onError: logFocusError });
    return cancel;
  }, [expanded]);
}
