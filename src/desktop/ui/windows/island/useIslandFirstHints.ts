import { useMemo } from "react";
import { useIslandContributed } from "../../features/plugin-kernel/useIslandContributions";
import type { HintSignal } from "./first-hints/hints";
import { useFirstHints } from "./first-hints/useFirstHints";
import type { IslandMode } from "./types";

export function useIslandFirstHints({
  mode,
  isTucked,
  quiet,
  demoActive,
  pageSwipe,
  islandExpandShortcut,
}: {
  mode: IslandMode;
  isTucked: boolean;
  quiet: boolean;
  demoActive: boolean;
  pageSwipe: boolean;
  islandExpandShortcut: string;
}) {
  const { busy, hints } = useIslandContributed();
  const agent = hints.has("agent");
  const message = hints.has("message");
  const signals = useMemo(() => {
    const fired: HintSignal[] = [];
    if (agent) fired.push("agent");
    if (message) fired.push("message");
    if (isTucked) fired.push("tuck");
    return fired;
  }, [agent, isTucked, message]);
  return useFirstHints(
    { signals, opened: mode === "expanded", context: { pageSwipe, islandExpandShortcut } },
    {
      canShow: mode === "collapsed" && !isTucked && !busy,
      paused: quiet || demoActive,
    },
  );
}
