import { useCallback, useEffect, useState } from "react";
import { actionsV1, commandsV1, type ActionBroken, type ActionEntry, type CommandItem } from "@fuyu/plugin-services";
import { windowServices } from "../../plugin-kernel/services";
import { OWNER } from "../plugin/owner.ts";
import { stateUnreadable } from "./hostAway.ts";

export const actionsClient = windowServices.get(actionsV1);
export const commandsClient = windowServices.get(commandsV1);

export type ActionListState = {
  entries: ActionEntry[] | null;
  broken: ActionBroken[];
  failure: unknown;
  commands: ReadonlyMap<string, CommandItem>;
  refresh: () => void;
};

const ownCommands = (items: readonly CommandItem[]) => new Map(items.filter((item) => item.pluginId === OWNER).map((item) => [item.id, item]));

export function useActionList(): ActionListState {
  const [entries, setEntries] = useState<ActionEntry[] | null>(null);
  const [broken, setBroken] = useState<ActionBroken[]>([]);
  const [failure, setFailure] = useState<unknown>(null);
  const [commands, setCommands] = useState<ReadonlyMap<string, CommandItem>>(new Map());

  const refresh = useCallback(() => {
    actionsClient
      .list()
      .then((answer) => {
        setEntries(answer.actions);
        setBroken(answer.broken);
        setFailure(null);
      })
      .catch((error: unknown) => {
        if (stateUnreadable(error)) setEntries(null);
        setFailure(error);
      });
    commandsClient
      .list()
      .then((answer) => setCommands(ownCommands(answer.items)))
      .catch(() => undefined);
  }, []);

  useEffect(() => {
    refresh();
    const offChanged = actionsClient.on("changed", refresh);
    const offCommands = commandsClient.on("changed", (next) => setCommands(ownCommands(next.items)));
    const offWatch = windowServices.watch(refresh);
    return () => {
      void offChanged();
      void offCommands();
      offWatch();
    };
  }, [refresh]);

  return { entries, broken, failure, commands, refresh };
}
