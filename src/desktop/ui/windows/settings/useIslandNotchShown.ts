import { useEffect, useState } from "react";
import { isTauri } from "@tauri-apps/api/core";
import { getIslandNotch, listenIslandNotch, type IslandNotch } from "../island/api";

function matchesNotch(notch: IslandNotch | null, realOnly: boolean) {
  return notch !== null && (!realOnly || !notch.simulated);
}

export function useIslandNotchInfo() {
  const [notch, setNotch] = useState<IslandNotch | null>(null);

  useEffect(() => {
    if (!isTauri()) return;
    let didCancel = false;
    let unlisten: (() => void) | null = null;
    void listenIslandNotch((next) => setNotch(next))
      .then((nextUnlisten) => {
        if (didCancel) {
          nextUnlisten();
          return;
        }
        unlisten = nextUnlisten;
        return getIslandNotch().then((next) => {
          if (!didCancel) setNotch(next);
        });
      })
      .catch((error) => {
        console.error("Failed to track the island notch", error);
      });
    return () => {
      didCancel = true;
      unlisten?.();
    };
  }, []);

  return notch;
}

export function useIslandNotchShown(realOnly = false) {
  return matchesNotch(useIslandNotchInfo(), realOnly);
}
