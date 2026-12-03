import { useEffect, useState } from "react";
import { commandsV1, type CommandItem } from "@fuyu/plugin-services";
import { windowServices } from "../../features/plugin-kernel/services";
import { localizedTitle } from "../../features/plugin-kernel/slotTitle";

const commandsClient = windowServices.get(commandsV1);
const SEPARATOR = "\n";

export type IslandMenuCommandRow = { id: string; name: string; shown: false; command: true };

export function islandMenuCommands(items: readonly CommandItem[]): CommandItem[] {
  return items.filter((item) => item.active && item.menus?.includes("island"));
}

export function commandRows(items: readonly CommandItem[], locale: string): IslandMenuCommandRow[] {
  return items.map((item) => ({ id: `${item.pluginId}${SEPARATOR}${item.id}`, name: localizedTitle(item.title, locale) ?? item.id, shown: false, command: true }));
}

export function runIslandMenuCommand(id: string) {
  const at = id.indexOf(SEPARATOR);
  if (at <= 0) return;
  void commandsClient.run({ plugin: id.slice(0, at), command: id.slice(at + SEPARATOR.length) }).catch((error: unknown) => console.error(`Failed to run ${id.replace(SEPARATOR, " ")} from the island menu`, error));
}

export function useIslandMenuCommands(): CommandItem[] {
  const [items, setItems] = useState<CommandItem[]>([]);
  useEffect(() => {
    let alive = true;
    const keep = (next: CommandItem[]) => alive && setItems(islandMenuCommands(next));
    const refresh = () => void commandsClient.list().then((result) => keep(result.items)).catch(() => keep([]));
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
