import { useCallback, useEffect, useState } from "react";
import { useIslandContributed } from "../../features/plugin-kernel/useIslandContributions";
import type { IslandSettings } from "../../lib/settings/types";
import { listenIslandBannerHover } from "./api";
import { shouldCollapseOnLeave } from "./hoverCollapse";
import { noteHoverOpen } from "./hoverOpenClick.ts";
import { useHoverExpand } from "./useHoverExpand";
import { useHoverFocus } from "./useHoverFocus";
import { useIslandFocused } from "./useIslandFocused";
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
  holdOpen?: boolean;
};

export function useIslandHover({ settings, navigation, quiet, homePage, openEnabledPage, hasOpenPopup = false, holdOpen = false }: IslandHoverOptions) {
  const {
    mode, page, isTucked, isPeeking, openedByHover,
    collapseIsland, revealIsland, peekIsland, retractsAfterPeek, resumePeek, markHoverOpen,
  } = navigation;
  const { reveal } = useIslandContributed();
  const [bannerHovered, setBannerHovered] = useState(false);
  const islandFocused = useIslandFocused(mode === "expanded");
  useEffect(() => {
    let cancelled = false;
    let unlisten: (() => void) | null = null;
    void listenIslandBannerHover((inside) => {
      if (!cancelled) setBannerHovered(inside);
    }).then((stop) => {
      if (cancelled) stop();
      else unlisten = stop;
    }).catch(() => {});
    return () => {
      cancelled = true;
      unlisten?.();
    };
  }, []);
  const openCurrentPage = useCallback(
    () => openEnabledPage(homePage),
    [homePage, openEnabledPage],
  );
  const openFromTuckedHover = useCallback(() => {
    noteHoverOpen();
    openCurrentPage();
    markHoverOpen();
  }, [markHoverOpen, openCurrentPage]);
  useHoverExpand({
    expandOnHover: settings.expandTrigger === "hover" && !quiet,
    collapseOnLeave: shouldCollapseOnLeave({
      expandTrigger: settings.expandTrigger,
      clickCollapseOnLeave: settings.clickCollapseOnLeave,
      collapseMode: settings.collapseMode,
      pageCollapseModes: settings.pageCollapseModes,
      page,
      openedByHover,
      quiet,
      hasOpenPopup,
      holdOpen,
      islandFocused,
    }),
    openedByHover,
    delayMs: settings.hoverExpandDelayMs,
    paused: reveal.pauseHover || hasOpenPopup,
    bannerHovered,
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
