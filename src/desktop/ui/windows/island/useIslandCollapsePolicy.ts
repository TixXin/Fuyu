import { useCallback, useSyncExternalStore } from "react";
import { hasCollapseHoldForPage, subscribeCollapseHold } from "../../lib/island-collapse-hold/store";
import type { IslandSettings } from "../../lib/settings/types";
import { shouldAllowBlankCollapse, shouldCollapseOnBlur, shouldShowCollapseButton, staysOpenWhenIdle } from "./hoverCollapse";
import type { IslandMode, IslandPage } from "./types";

export function useIslandCollapsePolicy(
  settings: Pick<IslandSettings, "collapseMode" | "pageCollapseModes">,
  mode: IslandMode,
  page: IslandPage,
) {
  const getSnapshot = useCallback(() => hasCollapseHoldForPage(page), [page]);
  const holdOpen = useSyncExternalStore(subscribeCollapseHold, getSnapshot, () => false);
  return {
    holdOpen,
    collapseOnBlur: shouldCollapseOnBlur({
      expanded: mode === "expanded",
      collapseMode: settings.collapseMode,
      pageCollapseModes: settings.pageCollapseModes,
      page,
      holdOpen,
    }),
    showCollapseButton: shouldShowCollapseButton({
      collapseMode: settings.collapseMode,
      pageCollapseModes: settings.pageCollapseModes,
      page,
      holdOpen,
    }),
    staysOpenWhenIdle: staysOpenWhenIdle({
      expanded: mode === "expanded",
      collapseMode: settings.collapseMode,
      pageCollapseModes: settings.pageCollapseModes,
      page,
      holdOpen,
    }),
    allowBlankCollapse: shouldAllowBlankCollapse({
      collapseMode: settings.collapseMode,
      pageCollapseModes: settings.pageCollapseModes,
      page,
    }),
  };
}
