import type { IslandMode } from "./types";
import type { IslandOnTaskbar } from "./useIslandOnTaskbar";

export function taskbarBarStays(onTaskbar: Pick<IslandOnTaskbar, "placed" | "lift">, docked: boolean): boolean {
  return onTaskbar.placed && onTaskbar.lift > 0 && docked;
}

export function taskbarBarMode(mode: IslandMode, stays: boolean): IslandMode {
  return stays ? "collapsed" : mode;
}
