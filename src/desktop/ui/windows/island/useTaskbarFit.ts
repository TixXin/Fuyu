import { useState } from "react";
import { alignCollapsedIslandWidth } from "./layout";
import { fitTaskbar, FREE_FIT, TASKBAR_ICON_WIDTH } from "./taskbarRoom";
import type { IslandOnTaskbar } from "./useIslandOnTaskbar";

export type TaskbarFitView = { width: number; cap: number; iconOnly: boolean };

export function useTaskbarFit(onTaskbar: IslandOnTaskbar, natural: number, scale: number, barCap: number): TaskbarFitView {
  const [held, setHeld] = useState(FREE_FIT);
  const measured = onTaskbar.placed && onTaskbar.room > 0 ? Math.floor(onTaskbar.room / scale) : null;
  const fit = fitTaskbar(held, measured, natural);
  if (fit !== held) setHeld(fit);
  if (fit.iconNeed !== null) return { width: TASKBAR_ICON_WIDTH, cap: barCap, iconOnly: true };
  if (fit.room === null) return { width: natural, cap: barCap, iconOnly: false };
  const width = natural <= fit.room ? natural : alignCollapsedIslandWidth(fit.room, window.innerWidth, window.devicePixelRatio, 0, fit.room, fit.room - 4);
  return { width, cap: Math.min(barCap, fit.room), iconOnly: false };
}
