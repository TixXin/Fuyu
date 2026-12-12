import { useCallback, useEffect, useRef, type PointerEvent as ReactPointerEvent } from "react";
import { clamp } from "../../utils/number";

function setPointer(island: HTMLElement, x: string, y: string) {
  const layer = island.querySelector<HTMLElement>(".island__glass");
  layer?.style.setProperty("--glass-pointer-x", x);
  layer?.style.setProperty("--glass-pointer-y", y);
}

export function useGlassPointer(isLiquidGlass: boolean) {
  const glassFrameRef = useRef<number | null>(null);

  useEffect(
    () => () => {
      if (glassFrameRef.current !== null) {
        window.cancelAnimationFrame(glassFrameRef.current);
      }
    },
    [],
  );

  const handleGlassPointerMove = useCallback(
    (event: ReactPointerEvent<HTMLElement>) => {
      if (
        !isLiquidGlass ||
        window.matchMedia("(prefers-reduced-motion: reduce)").matches ||
        glassFrameRef.current !== null
      ) {
        return;
      }

      const island = event.currentTarget;
      const { clientX, clientY } = event;

      glassFrameRef.current = window.requestAnimationFrame(() => {
        glassFrameRef.current = null;
        const rect = island.getBoundingClientRect();
        setPointer(
          island,
          String(clamp((clientX - rect.left) / rect.width, 0, 1)),
          String(clamp((clientY - rect.top) / rect.height, 0, 1)),
        );
      });
    },
    [isLiquidGlass],
  );

  const resetGlassPointer = useCallback(
    (event: ReactPointerEvent<HTMLElement>) => {
      if (!isLiquidGlass) {
        return;
      }

      if (glassFrameRef.current !== null) {
        window.cancelAnimationFrame(glassFrameRef.current);
        glassFrameRef.current = null;
      }

      setPointer(event.currentTarget, "0.5", "0.18");
    },
    [isLiquidGlass],
  );

  return { handleGlassPointerMove, resetGlassPointer };
}
