import { useEffect, useState } from "react";
import { isTauri } from "@tauri-apps/api/core";
import { getIslandEdge, listenIslandEdge, type IslandEdge } from "./api.ts";

export type IslandSide = Extract<IslandEdge, "left" | "right">;

export function islandSideOf(edge: IslandEdge | null): IslandSide | null {
  return edge === "left" || edge === "right" ? edge : null;
}

export function useIslandEdge() {
  const [edge, setEdge] = useState<IslandEdge | null>(null);

  useEffect(() => {
    if (!isTauri()) return;
    let didCancel = false;
    let unlisten: (() => void) | null = null;
    void listenIslandEdge((next) => setEdge(next))
      .then((nextUnlisten) => {
        if (didCancel) {
          nextUnlisten();
          return;
        }
        unlisten = nextUnlisten;
        return getIslandEdge().then((current) => {
          if (!didCancel) setEdge(current);
        });
      })
      .catch((error) => {
        console.error("Failed to track the island side", error);
      });
    return () => {
      didCancel = true;
      unlisten?.();
    };
  }, []);

  return edge;
}

export function useIslandSide() {
  return islandSideOf(useIslandEdge());
}
