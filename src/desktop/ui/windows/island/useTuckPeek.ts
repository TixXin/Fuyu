import { useEffect, useState } from "react";
import { hasActiveIslandBanner, listenIslandHover, listenIslandPositionChanged, listenIslandPositionCleared } from "./api";
import { isIslandHeld } from "./islandHold";
import { isEditingText } from "./useHoverExpand";

const PEEK_RETRACT_DELAY_MS = 300;

export function useTuckPeek(isPeeking: boolean, onRetract: () => void, delayMs: number = PEEK_RETRACT_DELAY_MS, waitForBanner = false) {
  const [isHovering, setIsHovering] = useState(false);

  useEffect(() => {
    let didCancel = false;
    let unlisten: (() => void) | null = null;

    void listenIslandHover(setIsHovering)
      .then((nextUnlisten) => {
        if (didCancel) nextUnlisten();
        else unlisten = nextUnlisten;
      })
      .catch((error) => {
        console.error("Failed to listen for island hover", error);
      });

    return () => {
      didCancel = true;
      unlisten?.();
    };
  }, []);

  const [isPressing, setIsPressing] = useState(false);
  useEffect(() => {
    let didCancel = false;
    const unlistens: (() => void)[] = [];
    const release = () => setIsPressing(false);
    for (const listening of [listenIslandPositionChanged(release), listenIslandPositionCleared(release)]) {
      void listening
        .then((unlisten) => {
          if (didCancel) unlisten();
          else unlistens.push(unlisten);
        })
        .catch((error) => console.error("Failed to listen for the end of an island drag", error));
    }
    return () => {
      didCancel = true;
      unlistens.forEach((unlisten) => unlisten());
    };
  }, []);
  useEffect(() => {
    const press = () => setIsPressing(true);
    const release = () => setIsPressing(false);
    window.addEventListener("pointerdown", press, true);
    window.addEventListener("pointerup", release, true);
    window.addEventListener("pointercancel", release, true);
    window.addEventListener("blur", release);
    return () => {
      window.removeEventListener("pointerdown", press, true);
      window.removeEventListener("pointerup", release, true);
      window.removeEventListener("pointercancel", release, true);
      window.removeEventListener("blur", release);
    };
  }, []);

  useEffect(() => {
    if (!isPeeking || isHovering || isPressing) return;
    let timer: number | undefined;
    const retract = () => {
      if (isEditingText() || isIslandHeld() || (waitForBanner && hasActiveIslandBanner())) {
        timer = window.setTimeout(retract, Math.max(delayMs, 200));
        return;
      }
      onRetract();
    };
    timer = window.setTimeout(retract, delayMs);
    return () => window.clearTimeout(timer);
  }, [delayMs, isHovering, isPeeking, isPressing, onRetract, waitForBanner]);
}
