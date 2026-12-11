import type { CommandItem } from "@fuyu/plugin-services";
import { localizedTitle } from "../../plugin-kernel/slotTitle.ts";

export type FileHandlerSource = "drop" | "open-with" | "context-menu";

export const MAX_HANDLED_FILES = 200;
export const MAX_NOTICE_OFFERS = 6;

export type HandlerEntry = {
  pluginId: string;
  commandId: string;
  handlerId: string;
  title: Record<string, string>;
  extensions: string[];
  multiple: boolean;
};

export type Offer = { key: string; entry: HandlerEntry; calls: string[][] };

export function collectHandlers(items: readonly CommandItem[]): HandlerEntry[] {
  const entries: HandlerEntry[] = [];
  for (const item of items) {
    if (!item.active) continue;
    for (const handler of item.fileHandlers ?? []) {
      entries.push({
        pluginId: item.pluginId,
        commandId: item.id,
        handlerId: handler.id,
        title: handler.title,
        extensions: handler.extensions.map((extension) => extension.toLowerCase()),
        multiple: handler.multiple,
      });
    }
  }
  return entries;
}

export function extensionOf(path: string): string {
  const name = path.slice(Math.max(path.lastIndexOf("/"), path.lastIndexOf("\\")) + 1);
  const dot = name.lastIndexOf(".");
  return dot > 0 ? name.slice(dot + 1).toLowerCase() : "";
}

export function fileNameOf(path: string): string {
  return path.slice(Math.max(path.lastIndexOf("/"), path.lastIndexOf("\\")) + 1);
}

export function registeredExtensions(entries: readonly HandlerEntry[]): string[] {
  return [...new Set(entries.flatMap((entry) => entry.extensions))].sort();
}

export function offerKey(entry: HandlerEntry): string {
  return `${entry.pluginId}\n${entry.commandId}\n${entry.handlerId}`;
}

export function offersFor(entries: readonly HandlerEntry[], paths: readonly string[]): Offer[] {
  const files = paths.slice(0, MAX_HANDLED_FILES);
  const offers: Offer[] = [];
  for (const entry of entries) {
    const matching = files.filter((path) => entry.extensions.includes(extensionOf(path)));
    if (matching.length === 0) continue;
    offers.push({ key: offerKey(entry), entry, calls: entry.multiple ? [matching] : matching.map((path) => [path]) });
  }
  return offers;
}

export function offerTitle(offer: Offer, locale: string): string {
  return localizedTitle(offer.entry.title, locale) ?? offer.entry.handlerId;
}

export function callArgs(files: string[], source: FileHandlerSource) {
  return { files, source };
}
