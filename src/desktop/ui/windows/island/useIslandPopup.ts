import { useState } from "react";
import { EXPANDED_ISLAND_WIDTH, POPUP_ISLAND_WIDTH } from "./layout";
import type { IslandMode } from "./types";

export function useIslandPopup(
  mode: IslandMode,
  showsCard: boolean,
  pageWidth: number | null = null,
  panelWidth = EXPANDED_ISLAND_WIDTH,
  wide = false,
  customWidth?: number,
) {
  const [kept, setKept] = useState(showsCard);
  if (mode === "expanded" && kept !== showsCard) setKept(showsCard);
  const popup = mode === "expanded" ? showsCard : kept;
  const popupWidth = wide ? panelWidth : (customWidth ?? POPUP_ISLAND_WIDTH);
  return { popup, expandedIslandWidth: popup ? popupWidth : pageWidth ?? panelWidth };
}
