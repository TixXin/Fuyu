import type { ExternalStorageConfig } from "./config.ts";

export interface ExternalDrive {
  id: string;
  root: string;
  name: string;
  letter?: string;
  fileSystem?: string;
  totalBytes: number | null;
  freeBytes: number | null;
  removable: boolean;
}

export type FileKind = "folder" | "image" | "video" | "audio" | "archive" | "doc" | "file";

export interface StorageEntry {
  name: string;
  path: string;
  isDir: boolean;
  size: number;
  mtimeMs: number;
  kind: FileKind;
}

export interface Breadcrumb {
  name: string;
  path: string;
}

export interface ClipboardItem {
  mode: "copy" | "cut";
  driveId: string;
  path: string;
  name: string;
  isDir: boolean;
}

export interface PendingPrompt {
  driveId: string;
  name: string;
  root: string;
  promptedAt: number;
}

export type PromptAnswer = "yes" | "no" | "snooze";

export interface ExternalStorageState {
  config: ExternalStorageConfig;
  platform: string;
  drives: ExternalDrive[];
  activeDriveId: string;
  currentPath: string;
  canGoUp: boolean;
  breadcrumbs: Breadcrumb[];
  entries: StorageEntry[];
  clipboard: ClipboardItem | null;
  pendingPrompt: PendingPrompt | null;
  busy: boolean;
  ejectingDriveId: string | null;
  canDragOut: boolean;
  notice: string | null;
  updatedAt: number;
}

export const METHODS = {
  getState: "getState",
  setConfig: "setConfig",
  refresh: "refresh",
  selectDrive: "selectDrive",
  navigate: "navigate",
  goUp: "goUp",
  openEntry: "openEntry",
  revealEntry: "revealEntry",
  renameEntry: "renameEntry",
  copyEntry: "copyEntry",
  cutEntry: "cutEntry",
  clearClipboard: "clearClipboard",
  paste: "paste",
  deleteEntry: "deleteEntry",
  dragEntry: "dragEntry",
  sendToShelf: "sendToShelf",
  ejectDrive: "ejectDrive",
  respondPrompt: "respondPrompt",
} as const;

export const TOPICS = {
  state: "state",
} as const;

export function formatBytes(bytes: number | null | undefined): string {
  if (typeof bytes !== "number" || !Number.isFinite(bytes) || bytes < 0) return "—";
  if (bytes < 1024) return `${Math.round(bytes)} B`;
  const units = ["KB", "MB", "GB", "TB"];
  let value = bytes / 1024;
  let idx = 0;
  while (value >= 1024 && idx < units.length - 1) {
    value /= 1024;
    idx += 1;
  }
  return `${value >= 100 ? Math.round(value) : value.toFixed(1)} ${units[idx]}`;
}
