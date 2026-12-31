import { useCallback, useEffect, useState } from "react";
import { useIslandContributed } from "../../features/plugin-kernel/useIslandContributions";
import type { IslandSettings } from "../../lib/settings/types";
import { listenIslandBannerHover, listenIslandEdgePush } from "./api";
import { shouldCollapseOnLeave } from "./hoverCollapse";
import { noteHoverOpen } from "./hoverOpenClick.ts";
import { useHoverExpand } from "./useHoverExpand";
import { useHoverFocus } from "./useHoverFocus";
import { useIslandFocused } from "./useIslandFocused";
import type { useIslandNavigation } from "./useIslandNavigation";
import { usePanelPreview } from "./usePanelPreview";
import { usePeekPress } from "./usePeekPress";
import { useTuckedHoverOpen } from "./useTuckedHoverOpen";
import type { IslandPage } from "./types";

type IslandHoverOptions = {
  settings: IslandSettings;
  navigation: ReturnType<typeof useIslandNavigation>;
  blocksInput: boolean;
  peekActsAsOut?: boolean;
  homePage: IslandPage;
  openEnabledPage: (page: IslandPage) => void;
  hasOpenPopup?: boolean;
  holdOpen?: boolean;
};

export function useIslandHover({ settings, navigation, blocksInput, peekActsAsOut = false, homePage, openEnabledPage, hasOpenPopup = false, holdOpen = false }: IslandHoverOptions) {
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
  usePeekPress(mode === "collapsed" && (isPeeking || (isTucked && peekActsAsOut)), openCurrentPage);
  const openFromTuckedHover = useCallback(() => {
    noteHoverOpen();
    openCurrentPage();
    markHoverOpen();
  }, [markHoverOpen, openCurrentPage]);
  useEffect(() => {
    if (settings.expandTrigger !== "edgePush" || blocksInput || reveal.pauseHover || hasOpenPopup || mode !== "collapsed" || isTucked || isPeeking) {
      return;
    }
    let cancelled = false;
    let unlisten: (() => void) | null = null;
    void listenIslandEdgePush(() => {
      openFromTuckedHover();
    })
      .then((stop) => {
        if (cancelled) stop();
        else unlisten = stop;
      })
      .catch(() => {});
    return () => {
      cancelled = true;
      unlisten?.();
    };
  }, [blocksInput, hasOpenPopup, isPeeking, isTucked, mode, openFromTuckedHover, reveal.pauseHover, settings.expandTrigger]);
  useHoverExpand({
    expandOnHover: settings.expandTrigger === "hover" && !blocksInput,
    collapseOnLeave: shouldCollapseOnLeave({
      expandTrigger: settings.expandTrigger,
      clickCollapseOnLeave: settings.clickCollapseOnLeave,
      collapseMode: settings.collapseMode,
      pageCollapseModes: settings.pageCollapseModes,
      page,
      openedByHover,
      quiet: blocksInput,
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
    opensPanel: !blocksInput && (settings.tuckedHoverAction === "expand" || (peekActsAsOut && settings.expandTrigger === "hover")),
    delayMs: settings.hoverExpandDelayMs,
    peekDelayMs: settings.tuckedHoverDelayMs,
    isTucked,
    isPeeking: isPeeking && mode === "collapsed",
    onPeek: peekIsland,
    onOpen: openFromTuckedHover,
    retractsAfterPeek,
    resumePeek,
  });
  useHoverFocus(mode, blocksInput || !settings.hoverTakesKeyboard);
  usePanelPreview({ mode, onExpand: openCurrentPage, onCollapse: collapseIsland, onReveal: revealIsland });
  return hoverTucked;
}
