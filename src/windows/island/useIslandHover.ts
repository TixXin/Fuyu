import { useCallback } from "react";
import { useIslandContributed } from "../../features/plugin-kernel/useIslandContributions";
import type { IslandSettings } from "../../lib/settings/types";
import { shouldCollapseOnLeave } from "./hoverCollapse";
import { useHoverExpand } from "./useHoverExpand";
import { useHoverFocus } from "./useHoverFocus";
import type { useIslandNavigation } from "./useIslandNavigation";
import { usePanelPreview } from "./usePanelPreview";
import { useTuckedHoverOpen } from "./useTuckedHoverOpen";
import type { IslandPage } from "./types";

type IslandHoverOptions = {
  settings: IslandSettings;
  navigation: ReturnType<typeof useIslandNavigation>;
  quiet: boolean;
  homePage: IslandPage;
  openEnabledPage: (page: IslandPage) => void;
  hasOpenPopup?: boolean;
};

export function useIslandHover({ settings, navigation, quiet, homePage, openEnabledPage, hasOpenPopup = false }: IslandHoverOptions) {
  const {
    mode, isTucked, isPeeking, openedByHover,
    collapseIsland, revealIsland, peekIsland, retractsAfterPeek, resumePeek, markHoverOpen,
  } = navigation;
  const { reveal } = useIslandContributed();
  const openCurrentPage = useCallback(
    () => openEnabledPage(homePage),
    [homePage, openEnabledPage],
  );
  const openFromTuckedHover = useCallback(() => {
    openCurrentPage();
    markHoverOpen();
  }, [markHoverOpen, openCurrentPage]);
  useHoverExpand({
    expandOnHover: settings.expandTrigger === "hover" && !quiet,
    collapseOnLeave: shouldCollapseOnLeave({
      expandTrigger: settings.expandTrigger,
      clickCollapseOnLeave: settings.clickCollapseOnLeave,
      openedByHover,
      quiet,
      hasOpenPopup,
    }),
    openedByHover,
    delayMs: settings.hoverExpandDelayMs,
    paused: reveal.pauseHover || hasOpenPopup,
    collapseDelayMs: settings.hoverCollapseDelayMs,
    mode,
    isTucked: isTucked || isPeeking,
    onExpand: openCurrentPage,
    onCollapse: collapseIsland,
  });
  const hoverTucked = useTuckedHoverOpen({
    opensPanel: settings.tuckedHoverAction === "expand" && !quiet,
    delayMs: settings.hoverExpandDelayMs,
    peekDelayMs: settings.tuckedHoverDelayMs,
    isTucked,
    isPeeking: isPeeking && mode === "collapsed",
    onPeek: peekIsland,
    onOpen: openFromTuckedHover,
    retractsAfterPeek,
    resumePeek,
  });
  useHoverFocus(mode, quiet || !settings.hoverTakesKeyboard);
  usePanelPreview({ mode, onExpand: openCurrentPage, onCollapse: collapseIsland, onReveal: revealIsland });
  return hoverTucked;
}
