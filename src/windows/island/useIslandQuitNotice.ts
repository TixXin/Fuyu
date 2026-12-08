import { useMemo } from "react";
import { useTranslation } from "../../i18n";
import type { IslandContribution } from "../../features/plugin-kernel/islandContributions";
import { useIslandContributions } from "../../features/plugin-kernel/useIslandContributions";
import { isMacOS } from "../../lib/platform";
import { useQuitConfirm } from "../../lib/quit-guard/useQuitConfirm";
import type { IslandMode } from "./types";

export const QUIT_GUARD_NOTICE_ID = "quit-guard";

const EMPTY: readonly IslandContribution[] = [];

export function useIslandQuitNotice(mode: IslandMode): boolean {
  const hint = useTranslation().common.quitConfirmHint;
  const active = useQuitConfirm(isMacOS);
  const contributions = useMemo<readonly IslandContribution[]>(
    () =>
      active && mode === "collapsed"
        ? [
            { kind: "notice", item: QUIT_GUARD_NOTICE_ID, measure: hint },
            { kind: "reveal", reveal: "always" },
          ]
        : EMPTY,
    [active, hint, mode],
  );
  useIslandContributions("quit-guard", "quit-guard", contributions);
  return active && mode === "expanded";
}
