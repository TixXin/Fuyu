import { useCallback, useEffect, useRef, useState } from "react";
import * as islandApi from "./api";
import type { IslandNotch } from "./api";
import { clearIslandPosition, loadIslandPosition, saveIslandPosition, type IslandPosition } from "./storage";
import { useHideHints } from "./useHideHints";
import { useIslandHoldListener } from "./islandHold";
import { useIslandNotch } from "./notch";

export function useIslandPosition() {
  const [isPositionDetached, setIsPositionDetached] = useState(() => loadIslandPosition() !== null);
  const islandPositionRef = useRef<IslandPosition | null>(loadIslandPosition());

  const notch = useIslandNotch();
  const notchRef = useRef(notch);
  notchRef.current = notch;
  const [leftNotch, setLeftNotch] = useState<IslandNotch | null>(null);
  const isOnNotch = notch !== null && notch !== leftNotch;

  const listeningRef = useRef<Promise<void>>(Promise.resolve());
  const reportsRef = useRef(0);

  const startIslandDrag = useCallback(() => {
    const from = notchRef.current;
    const reports = reportsRef.current;
    void islandApi.startIslandDrag()
      .then((started) => {
        if (!started || reportsRef.current !== reports) return;
        setIsPositionDetached(true);
        setLeftNotch(from);
      })
      .catch((error) => {
        console.error("Failed to start island drag", error);
      });
  }, []);

  useHideHints();
  useIslandHoldListener();

  useEffect(() => {
    let didCancel = false;
    let unlisten: (() => void) | null = null;

    listeningRef.current = islandApi.listenIslandPositionChanged(({ payload }) => {
      reportsRef.current += 1;
      islandPositionRef.current = payload;
      setIsPositionDetached(true);
      setLeftNotch(notchRef.current);
      saveIslandPosition(payload);
    })
      .then((nextUnlisten) => {
        if (didCancel) {
          nextUnlisten();
        } else {
          unlisten = nextUnlisten;
        }
      })
      .catch((error) => {
        console.error("Failed to listen for island position changes", error);
      });

    return () => {
      didCancel = true;
      unlisten?.();
    };
  }, []);

  useEffect(() => {
    let didCancel = false;
    let unlisten: (() => void) | null = null;

    void islandApi.listenIslandPositionCleared(() => {
      reportsRef.current += 1;
      islandPositionRef.current = null;
      setIsPositionDetached(false);
      clearIslandPosition();
    })
      .then((nextUnlisten) => {
        if (didCancel) {
          nextUnlisten();
        } else {
          unlisten = nextUnlisten;
        }
      })
      .catch((error) => {
        console.error("Failed to listen for the island's position being cleared", error);
      });

    return () => {
      didCancel = true;
      unlisten?.();
    };
  }, []);

  return { isPositionDetached: isPositionDetached && !isOnNotch, setIsPositionDetached, islandPositionRef, listeningRef, startIslandDrag };
}
