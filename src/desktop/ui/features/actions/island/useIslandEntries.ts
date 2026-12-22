import { useEffect, useState } from "react";
import { actionsV1, type ActionEntry } from "@fuyu/plugin-services";
import { windowServices } from "../../plugin-kernel/services";
import { stateUnreadable } from "../settings/hostAway.ts";
import { isIslandAction } from "./runModel.ts";

const actions = windowServices.get(actionsV1);

export function useIslandEntries(active: boolean): { entries: ActionEntry[] | null; unreadable: boolean } {
  const [entries, setEntries] = useState<ActionEntry[] | null>(null);
  const [unreadable, setUnreadable] = useState(false);
  useEffect(() => {
    if (!active) return;
    let live = true;
    const load = () => {
      void actions.list().then(
        (answer) => {
          if (!live) return;
          setEntries(answer.actions.filter(isIslandAction));
          setUnreadable(false);
        },
        (error: unknown) => {
          if (!live) return;
          const held = stateUnreadable(error);
          setUnreadable(held);
          setEntries((now) => (held ? null : now ?? []));
        },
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
  return { entries, unreadable };
}
