import { useEffect, useState } from "react";
import { isTauri } from "@tauri-apps/api/core";
import { getIslandEdge, listenIslandEdge, type IslandEdge } from "./api.ts";
import { followNative } from "./followNative.ts";

export type IslandSide = Extract<IslandEdge, "left" | "right">;

export function islandSideOf(edge: IslandEdge | null): IslandSide | null {
  return edge === "left" || edge === "right" ? edge : null;
}

export function useIslandEdge() {
  const [edge, setEdge] = useState<IslandEdge | null>(null);

  useEffect(() => {
    if (!isTauri()) return;
    return followNative(listenIslandEdge, getIslandEdge, setEdge, (error) => {
      console.error("Failed to track the island side", error);
    });
  }, []);

  return edge;
}

export function useIslandSide() {
  return islandSideOf(useIslandEdge());
}
