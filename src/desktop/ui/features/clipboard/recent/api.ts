import { invoke } from "@tauri-apps/api/core";
import type { ClipboardHistoryItem } from "../api";

export type ClipboardRecentItem = {
  id: string;
  kind: ClipboardHistoryItem["kind"];
  preview: string;
  files: number;
  copiedAt: number;
};

export type ClipboardRecent = { conceal: boolean; items: ClipboardRecentItem[] };

export function getClipboardRecent() {
  return invoke<ClipboardRecent>("get_clipboard_recent");
}
