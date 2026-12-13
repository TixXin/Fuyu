import type { CommandItem } from "@fuyu/plugin-services";
import { localizedTitle } from "../../plugin-kernel/slotTitle.ts";

export type FileHandlerSource = "drop" | "open-with" | "context-menu";

export const MAX_HANDLED_FILES = 200;
export const MAX_NOTICE_OFFERS = 6;
export const DIRECTORY_EXTENSION = "directory";
export const WILDCARD_EXTENSION = "*";

const DIRECTORY_TOKENS = new Set([DIRECTORY_EXTENSION, "folder"]);
const NON_REGISTRY_TOKENS = new Set([WILDCARD_EXTENSION, DIRECTORY_EXTENSION, "folder"]);

export type HandlerEntry = {
  pluginId: string;
  commandId: string;
  handlerId: string;
  title: Record<string, string>;
  extensions: string[];
  multiple: boolean;
};

export type Offer = { key: string; entry: HandlerEntry; calls: string[][] };

export type OffersOptions = {
  directories?: ReadonlySet<string>;
};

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
  const trimmed = path.replace(/[\\/]+$/, "");
  const target = trimmed || path;
  return target.slice(Math.max(target.lastIndexOf("/"), target.lastIndexOf("\\")) + 1);
}

export function registeredExtensions(entries: readonly HandlerEntry[]): string[] {
  return [...new Set(entries.flatMap((entry) => entry.extensions).filter((ext) => !NON_REGISTRY_TOKENS.has(ext)))].sort();
}

export function offerKey(entry: HandlerEntry): string {
  return `${entry.pluginId}\n${entry.commandId}\n${entry.handlerId}`;
}

export function matchesHandlerPath(entry: HandlerEntry, path: string, directories?: ReadonlySet<string>): boolean {
  if (directories?.has(path)) {
    return entry.extensions.some((extension) => extension === WILDCARD_EXTENSION || DIRECTORY_TOKENS.has(extension));
  }
  if (entry.extensions.includes(WILDCARD_EXTENSION)) return true;
  const extension = extensionOf(path);
  return extension !== "" && entry.extensions.includes(extension);
}

export function offersFor(entries: readonly HandlerEntry[], paths: readonly string[], options?: OffersOptions): Offer[] {
  const files = paths.slice(0, MAX_HANDLED_FILES);
  const directories = options?.directories;
  const offers: Offer[] = [];
  for (const entry of entries) {
    const matching = files.filter((path) => matchesHandlerPath(entry, path, directories));
    if (matching.length === 0) continue;
    offers.push({ key: offerKey(entry), entry, calls: entry.multiple ? [matching] : matching.map((path) => [path]) });
  }
  return offers;
}

export function offerTitle(offer: Offer, locale: string): string {
  return localizedTitle(offer.entry.title, locale) ?? offer.entry.handlerId;
}

export type FileHandlerCallArgs = {
  files: string[];
  source: FileHandlerSource;
  [key: string]: string | string[];
};

export function callArgs(files: string[], source: FileHandlerSource, directories?: readonly string[]): FileHandlerCallArgs {
  if (directories && directories.length > 0) {
    const dirSet = new Set(directories);
    const matchedDirs = files.filter((file) => dirSet.has(file));
    if (matchedDirs.length > 0) return { files, source, directories: matchedDirs };
  }
  return { files, source };
}
