import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { openUrl } from "@tauri-apps/plugin-opener";

export const CLIPBOARD_LINKS_CHANGED_EVENT = "clipboard-links-changed";
export type ClipboardLinkMatching = "any" | "web";
export type ClipboardLinkSettings = { notice: boolean; matching: ClipboardLinkMatching; blockedSites: string[]; onlySites: string[] };
export type ClipboardLink = { id: string; url: string; title: string; addedAt: number };
export type ClipboardLinks = { version: number; settings: ClipboardLinkSettings; links: ClipboardLink[] };

export function getClipboardLinks() {
  return invoke<ClipboardLinks>("get_clipboard_links");
}

export function addClipboardLink(url: string, title?: string) {
  return invoke<ClipboardLinks>("add_clipboard_link", { url, title: title ?? null });
}

export function removeClipboardLink(id: string) {
  return invoke<ClipboardLinks>("remove_clipboard_link", { id });
}

export function moveClipboardLink(id: string, to: number) {
  return invoke<ClipboardLinks>("move_clipboard_link", { id, to });
}

export function setClipboardLinkSettings(settings: ClipboardLinkSettings) {
  return invoke<ClipboardLinks>("set_clipboard_link_settings", { settings });
}

export function exportClipboardLinks() {
  return invoke<string>("export_clipboard_links");
}

export function importClipboardLinks(content: string) {
  return invoke<number>("import_clipboard_links", { content });
}

export function openClipboardLink(url: string) {
  return openUrl(url);
}

export function listenClipboardLinksChanged(handler: (links: ClipboardLinks) => void) {
  return listen<ClipboardLinks>(CLIPBOARD_LINKS_CHANGED_EVENT, ({ payload }) => handler(payload));
}
