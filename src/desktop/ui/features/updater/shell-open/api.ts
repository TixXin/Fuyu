import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import type { FileHandlerSource } from "./fileHandlers.ts";

export const SHELL_FILES_EVENT = "shell-files-open";

export type ShellIntegrationRequest = { enabled: boolean; extensions: string[]; menuLabel: string };

export type ShellIntegrationStatus = { supported: boolean; active: boolean; extensions: string[] };

export type ShellOpenBatch = {
  files: string[];
  directories?: string[];
  source: Exclude<FileHandlerSource, "drop">;
  rejected: number;
};

export type ClassifiedShellPaths = {
  files: string[];
  directories: string[];
  rejected: number;
};

export function syncShellIntegration(request: ShellIntegrationRequest) {
  return invoke<ShellIntegrationStatus>("shell_integration_sync", { request });
}

export function getShellIntegrationStatus() {
  return invoke<ShellIntegrationStatus>("shell_integration_status");
}

export function takePendingShellFiles() {
  return invoke<ShellOpenBatch[]>("take_pending_shell_files");
}

export function classifyShellPaths(paths: string[]) {
  return invoke<ClassifiedShellPaths>("classify_shell_paths", { paths });
}

export function listenShellFiles(handler: () => void) {
  return listen(SHELL_FILES_EVENT, () => handler());
}
