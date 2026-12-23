import { useCallback, useEffect } from "react";
import { notifyIslandIdleTucked, setIslandIdleTuckMs } from "../../features/plugin-kernel/islandIdleTuck";
import {
  isPluginRevealSuppressed,
  notifyIslandTucked,
  recordPluginRevealActivated,
} from "../../features/plugin-kernel/islandSurfaceDismiss";
import { useIslandContributed } from "../../features/plugin-kernel/useIslandContributions";
import type { IslandSettings } from "../../lib/settings/types";
import { isIslandHeld } from "./islandHold";
import { useIdleTuck, useRevealOnMessage, useRevealOnRequest } from "./useIslandAutomation";
import type { useIslandNavigation } from "./useIslandNavigation";
import { useIslandCollapsePolicy } from "./useIslandCollapsePolicy";
import { shouldRecallIdleTuck } from "./tuckRecall";
import { useIslandOnTaskbar } from "./useIslandOnTaskbar";
import { useTuckPeek } from "./useTuckPeek";

type IslandTuckingOptions = {
  settings: IslandSettings;
  navigation: ReturnType<typeof useIslandNavigation>;
};

export function useIslandTucking({ settings, navigation }: IslandTuckingOptions) {
  const { mode, page, isTucked, tuckSource, isPeeking, peekRetractDelayMs, idleTuck, revealIsland, endPeek } = navigation;
  const { reveal, revealPlugin, hold, holdRecall } = useIslandContributed();
  const onTaskbar = useIslandOnTaskbar().placed;
  const tuckWhenIdle = useCallback(
    () => idleTuck(settings.autoTuckRetract ? settings.autoTuckRetractDelayMs : null),
    [idleTuck, settings.autoTuckRetract, settings.autoTuckRetractDelayMs],
  );
  const revealFromAlways = useCallback(() => {
    if (revealPlugin.always) {
      if (isPluginRevealSuppressed(revealPlugin.always)) return;
      recordPluginRevealActivated(revealPlugin.always);
    }
    revealIsland();
  }, [revealPlugin.always, revealIsland]);
  const revealFromAllowed = useCallback(() => {
    if (revealPlugin.allowed) {
      if (isPluginRevealSuppressed(revealPlugin.allowed)) return;
      recordPluginRevealActivated(revealPlugin.allowed);
    }
    revealIsland();
  }, [revealPlugin.allowed, revealIsland]);
  useEffect(() => {
    if (isTucked) notifyIslandTucked();
  }, [isTucked]);
  useEffect(() => {
    setIslandIdleTuckMs(settings.autoTuck ? Math.round(settings.autoTuckSeconds * 1000) : null);
  }, [settings.autoTuck, settings.autoTuckSeconds]);
  useEffect(() => {
    if (isTucked && tuckSource === "idle") notifyIslandIdleTucked();
  }, [isTucked, tuckSource]);
  const { staysOpenWhenIdle } = useIslandCollapsePolicy(settings, mode, page);
  const canIdleTuck = settings.autoTuck && !onTaskbar && !reveal.pauseIdle && !hold && !staysOpenWhenIdle;
  useIdleTuck(canIdleTuck, settings.autoTuckSeconds, isTucked, `${mode}:${page}`, tuckWhenIdle, isIslandHeld);
  useRevealOnMessage(reveal.always, isTucked, revealFromAlways);
  useRevealOnRequest(revealIsland);
  useRevealOnMessage(reveal.allowed, isTucked && settings.revealOnMessage, revealFromAllowed);
  const recall = shouldRecallIdleTuck({ isTucked, tuckSource, hold: holdRecall || onTaskbar, autoTuck: settings.autoTuck });
  useEffect(() => {
    if (recall) revealIsland();
  }, [recall, revealIsland]);
  const autoTucked = tuckSource === "auto";
  useTuckPeek(isPeeking && !(autoTucked && reveal.pauseIdle), endPeek, peekRetractDelayMs ?? undefined, autoTucked);
}
