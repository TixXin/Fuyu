import { useEffect, useRef } from "react";
import { islandFailure, islandRefusal, setLocalIslandControl } from "../../features/plugin-kernel/islandControl";
import { ownIslandPage, showsOwnIslandPage } from "../../features/plugin-kernel/islandPageRequest";
import { takeIslandClickFocus } from "./api";
import { pageSlot } from "./slots/pageSlot";
import type { IslandMode, IslandPage } from "./types";
import { showIfHidden } from "./usePluginPageRequests";

const BUILTIN_TARGET_TO_PAGE: Readonly<Record<string, IslandPage>> = {
  todo: "todo",
  calendar: "calendar",
  timer: "timer",
  agent: "agents",
  music: "music",
  search: "search",
};

type IslandControlState = {
  mode: IslandMode;
  page: IslandPage;
  openEnabledPage: (page: IslandPage) => void;
  collapseIsland: () => void;
};

export function usePluginIslandControl(state: IslandControlState) {
  const latest = useRef(state);

  useEffect(() => {
    latest.current = state;
  });

  useEffect(
    () =>
      setLocalIslandControl({
        open: async (plugin, page) => {
          const found = ownIslandPage(plugin, page, pageSlot.items());
          if ("refusal" in found) throw islandRefusal(found.refusal, plugin, page);
          await showIfHidden();
          latest.current.openEnabledPage(found.page);
          await takeIslandClickFocus();
        },
        openBuiltin: async (_plugin, target) => {
          const mapped = BUILTIN_TARGET_TO_PAGE[target];
          if (!mapped) throw islandFailure("bad-params", `unsupported built-in page target: ${target}`);
          await showIfHidden();
          latest.current.openEnabledPage(mapped);
          await takeIslandClickFocus();
        },
        collapse: async (plugin) => {
          const { mode, page, collapseIsland } = latest.current;
          if (!showsOwnIslandPage(plugin, { mode, page }, pageSlot.items())) return false;
          collapseIsland();
          return true;
        },
      }),
    [],
  );
}
