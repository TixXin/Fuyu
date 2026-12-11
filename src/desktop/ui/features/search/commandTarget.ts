import type { CommandItem } from "@fuyu/plugin-services";
import type { FallbackItem } from "./fallbacks.ts";

export const COMMANDS_SOURCE = "commands";
const OWN_PLUGIN = "search";

export type CommandRef = { plugin: string; command: string };

export function commandOfEntry(entry: { source: string; id: string }): CommandRef | null {
  if (entry.source !== COMMANDS_SOURCE) return null;
  const at = entry.id.indexOf("#");
  if (at <= 0 || at === entry.id.length - 1) return null;
  return { plugin: entry.id.slice(0, at), command: entry.id.slice(at + 1) };
}

export const commandKey = (ref: CommandRef) => `${ref.plugin}#${ref.command}`;

const pick = (map: Record<string, string> | null | undefined, locale: string) => (map ? (map[locale] ?? map["zh-CN"] ?? map.en ?? Object.values(map)[0] ?? "") : "");

export function viewCommandsOf(items: readonly CommandItem[]): Map<string, CommandItem> {
  const found = new Map<string, CommandItem>();
  for (const item of items) {
    if (!item.active || item.pluginId === OWN_PLUGIN || (item.mode !== "view" && item.fallback !== true)) continue;
    found.set(commandKey({ plugin: item.pluginId, command: item.id }), item);
  }
  return found;
}

export function commandFallbackItems(commands: ReadonlyMap<string, CommandItem>, locale: string): FallbackItem[] {
  return [...commands.values()]
    .filter((item) => item.fallback === true)
    .map((item) => ({
      kind: "command",
      plugin: item.pluginId,
      command: item.id,
      title: pick(item.title, locale) || item.id,
      pluginName: pick(item.pluginName, locale) || item.pluginId,
      view: item.mode === "view",
    }));
}
