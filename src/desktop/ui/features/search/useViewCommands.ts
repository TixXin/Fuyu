import { useEffect, useMemo, useState } from "react";
import { commandsV1, type CommandItem } from "@fuyu/plugin-services";
import { windowServices } from "../plugin-kernel/services";
import { commandFallbackItems, viewCommandsOf } from "./commandTarget.ts";

export const commandsClient = windowServices.get(commandsV1);

export function useViewCommands(active: boolean, locale: string) {
  const [items, setItems] = useState<readonly CommandItem[]>([]);
  useEffect(() => {
    if (!active) return;
    let cancelled = false;
    const load = () => {
      commandsClient
        .list()
        .then((answer) => !cancelled && setItems(answer.items))
        .catch(() => undefined);
    };
    load();
    const off = commandsClient.on("changed", (event) => !cancelled && setItems(event.items));
    return () => {
      cancelled = true;
      void off();
    };
  }, [active]);
  const byKey = useMemo(() => viewCommandsOf(items), [items]);
  const fallbackItems = useMemo(() => commandFallbackItems(byKey, locale), [byKey, locale]);
  return { byKey, fallbackItems };
}
