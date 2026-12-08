import { useEffect, useRef } from "react";
import { takeIslandClickFocus } from "./api";
import { expandedByClick, retryClickFocus } from "./clickFocus";

function logFocusError(error: unknown) {
  console.error("Failed to focus the island after a click", error);
}

export function useClickFocus(expanded: boolean) {
  const pressedAt = useRef<number | null>(null);

  useEffect(() => {
    const note = () => {
      pressedAt.current = performance.now();
    };
    window.addEventListener("pointerdown", note, true);
    return () => window.removeEventListener("pointerdown", note, true);
  }, []);

  useEffect(() => {
    if (!expanded || !expandedByClick(pressedAt.current, performance.now())) return;
    return retryClickFocus(takeIslandClickFocus, { onError: logFocusError });
  }, [expanded]);
}
