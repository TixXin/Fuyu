import { useEffect, useState } from "react";
import { actionsV1, type ActionEntry } from "@fuyu/plugin-services";
import { windowServices } from "../../plugin-kernel/services";
import { isIslandAction } from "./runModel.ts";

const actions = windowServices.get(actionsV1);

export function useIslandEntries(active: boolean): ActionEntry[] | null {
  const [entries, setEntries] = useState<ActionEntry[] | null>(null);
  useEffect(() => {
    if (!active) return;
    let live = true;
    const load = () => {
      void actions.list().then(
        (answer) => live && setEntries(answer.actions.filter(isIslandAction)),
        () => live && setEntries((now) => now ?? []),
      );
    };
    load();
    const offChanged = actions.on("changed", load);
    const offWatch = windowServices.watch(load);
    return () => {
      live = false;
      void offChanged();
      offWatch();
    };
  }, [active]);
  return entries;
}
