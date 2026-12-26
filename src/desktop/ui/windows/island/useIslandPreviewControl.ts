import { useState } from "react";
import { useIslandContributed } from "../../features/plugin-kernel/useIslandContributions";
import type { IslandSettings } from "../../lib/settings/types";
import { hasActiveIslandBanner } from "./api";
import { buildPreviewCards, previewHeight, previewWidth } from "./hoverPreview";
import type { IslandMode, IslandPage } from "./types";
import { useHoverChipContext } from "./useHoverChipContext";
import { useHoverPreview } from "./useHoverPreview";

export function useIslandPreviewControl({
  settings,
  mode,
  side,
  blocksInput,
  onTaskbarPlaced,
  isTucked,
  homePage,
  collapsedIslandWidth,
  collapsedIslandHeight,
  expandedIslandWidth,
  onExpand,
}: {
  settings: IslandSettings;
  mode: IslandMode;
  side: string | null;
  blocksInput: boolean;
  onTaskbarPlaced: boolean;
  isTucked: boolean;
  homePage: IslandPage;
  collapsedIslandWidth: number;
  collapsedIslandHeight: number;
  expandedIslandWidth: number;
  onExpand: () => void;
}) {
  const contributed = useIslandContributed();
  const [pauseAutoExpand, setPauseAutoExpand] = useState(false);
  const previewEnabled = settings.expandTrigger === "preview" && side === null && !blocksInput && !onTaskbarPlaced;
  const paused = contributed.reveal.pauseHover || contributed.preview !== null || hasActiveIslandBanner();

  const summaryCards = buildPreviewCards(contributed.lines, {
    homePage,
    now: new Date(0),
    locale: "en",
    labels: {},
    hoverCards: contributed.hoverCards,
    sources: settings.previewSources,
    emptyAction: settings.previewEmptyAction,
    musicPlayback: contributed.playback ? { playing: true } : null,
  });

  const [openFlag, setOpenFlag] = useState(false);
  const contextualCard = useHoverChipContext({
    enabled: previewEnabled && settings.previewChipContext && mode === "collapsed" && !isTucked && !paused,
    previewOpen: openFlag,
    homePage,
    hoverCards: contributed.hoverCards,
  });

  const hasContent = contextualCard !== null || summaryCards.length > 0;
  const { previewOpen, closePreview } = useHoverPreview({
    enabled: previewEnabled,
    delayMs: settings.hoverExpandDelayMs,
    autoExpandMs: settings.previewAutoExpandMs,
    paused,
    hasContent,
    chipContext: settings.previewChipContext,
    pauseAutoExpand,
    mode,
    isTucked,
    onExpand,
  });

  if (openFlag !== previewOpen) {
    setOpenFlag(previewOpen);
  }

  const dualActive = !contextualCard && settings.previewLayout === "dual" && summaryCards.length > 1;
  const targetWidth = previewWidth(collapsedIslandWidth, expandedIslandWidth, dualActive);
  const targetHeight = previewHeight(collapsedIslandHeight);

  return {
    previewEnabled,
    previewOpen,
    previewWidth: targetWidth,
    previewHeight: targetHeight,
    contextualCard,
    setPauseAutoExpand,
    closePreview,
  };
}
