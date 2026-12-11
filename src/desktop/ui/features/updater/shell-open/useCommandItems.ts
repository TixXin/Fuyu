import { useEffect, useState } from "react";
import { commandsV1, type CommandItem } from "@fuyu/plugin-services";
import { windowServices } from "../../plugin-kernel/services";

const commandsClient = windowServices.get(commandsV1);

export function runPluginCommand(plugin: string, command: string, args: { files: string[]; source: string }) {
  return commandsClient.run({ plugin, command, args });
}

export function useCommandItems(): CommandItem[] | null {
  const [items, setItems] = useState<CommandItem[] | null>(null);
  useEffect(() => {
    let alive = true;
    const keep = (next: CommandItem[]) => alive && setItems(next);
    const refresh = () => void commandsClient.list().then((result) => keep(result.items)).catch(() => undefined);
    refresh();
    const offChanged = commandsClient.on("changed", (next) => keep(next.items));
    const offWatch = windowServices.watch(refresh);
    return () => {
      alive = false;
      void offChanged();
      offWatch();
    };
  }, []);
  return items;
}
