import { useEffect, useState } from "react";
import { isTauri } from "@tauri-apps/api/core";
import { getIslandNotch, listenIslandNotch, type IslandNotch } from "../island/api";

function matchesNotch(notch: IslandNotch | null, realOnly: boolean) {
  return notch !== null && (!realOnly || !notch.simulated);
}

export function useIslandNotchShown(realOnly = false) {
  const [shown, setShown] = useState(false);

  useEffect(() => {
    if (!isTauri()) return;
    let didCancel = false;
    let unlisten: (() => void) | null = null;
    void listenIslandNotch((notch) => setShown(matchesNotch(notch, realOnly)))
      .then((nextUnlisten) => {
        if (didCancel) {
          nextUnlisten();
          return;
        }
        unlisten = nextUnlisten;
        return getIslandNotch().then((notch) => {
          if (!didCancel) setShown(matchesNotch(notch, realOnly));
        });
      })
      .catch((error) => {
        console.error("Failed to track the island notch", error);
      });
    return () => {
      didCancel = true;
      unlisten?.();
    };
  }, [realOnly]);

  return shown;
}
