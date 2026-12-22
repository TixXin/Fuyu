import { useCallback, useEffect, useRef, useState } from "react";
import * as islandApi from "./api";
import { clearIslandPosition, loadIslandPosition, saveIslandPosition, type IslandPosition } from "./storage";
import { useHideHints } from "./useHideHints";
import { useIslandHoldListener } from "./islandHold";
import { useIslandNotch } from "./notch";

export function useIslandPosition() {
  const [isPositionDetached, setIsPositionDetached] = useState(() => loadIslandPosition() !== null);
  const islandPositionRef = useRef<IslandPosition | null>(loadIslandPosition());

  const notch = useIslandNotch();
  const [isOnNotch, setIsOnNotch] = useState(false);

  useEffect(() => {
    setIsOnNotch(notch !== null);
  }, [notch]);

  const startIslandDrag = useCallback(() => {
    setIsPositionDetached(true);
    setIsOnNotch(false);
    void islandApi.startIslandDrag().catch((error) => {
      setIsPositionDetached(isPositionDetached);
      setIsOnNotch(isOnNotch);
      console.error("Failed to start island drag", error);
    });
  }, [isOnNotch, isPositionDetached]);

  useHideHints();
  useIslandHoldListener();

  useEffect(() => {
    let didCancel = false;
    let unlisten: (() => void) | null = null;

    void islandApi.listenIslandPositionChanged(({ payload }) => {
      islandPositionRef.current = payload;
      setIsPositionDetached(true);
      setIsOnNotch(false);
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

  return { isPositionDetached: isPositionDetached && !isOnNotch, setIsPositionDetached, islandPositionRef, startIslandDrag };
}
