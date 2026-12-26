import type { IslandDockTarget } from "../../../lib/settings/api";
import { useIslandDockEdge } from "./useIslandDockEdge";
import { useIslandTaskbar } from "./useIslandTaskbar";

export function useIslandDock() {
  const edge = useIslandDockEdge() ?? "top";
  const taskbar = useIslandTaskbar();
  const onTaskbar = taskbar.docked && edge === "bottom";
  const target: IslandDockTarget = onTaskbar ? "taskbar" : edge;
  return { target, onTaskbar, taskbar };
}
