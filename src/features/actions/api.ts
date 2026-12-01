import { invoke } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";
import { revealItemInDir } from "@tauri-apps/plugin-opener";

export const ACTION_IMPORT_EVENT = "action-import-requested";

export type ActionRequest = { kind: "install"; id: string } | { kind: "link"; text: string } | { kind: "file"; fileName: string; text: string };

export function takePendingActionImport() {
  return invoke<ActionRequest | null>("take_pending_action_import");
}

export function onActionImportRequested(listener: () => void): Promise<UnlistenFn> {
  return listen(ACTION_IMPORT_EVENT, () => listener());
}

export function saveActionFile(fileName: string, content: string) {
  return invoke<string>("save_action_file", { fileName, content });
}

export function revealActionFile(path: string) {
  return revealItemInDir(path);
}
