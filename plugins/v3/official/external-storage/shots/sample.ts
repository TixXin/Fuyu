import { DEFAULT_CONFIG } from "../src/config.ts";
import type { ExternalDrive, ExternalStorageState, StorageEntry } from "../src/types.ts";

const NOW = Date.parse("2026-12-07T14:20:00");

const drives: ExternalDrive[] = [
  {
    id: "win:E:A1B2",
    root: "E:\\",
    name: "BackupUSB (E:)",
    letter: "E",
    fileSystem: "exFAT",
    totalBytes: 64 * 1024 ** 3,
    freeBytes: 41.2 * 1024 ** 3,
    removable: true,
  },
  {
    id: "win:F:C3D4",
    root: "F:\\",
    name: "CameraSD (F:)",
    letter: "F",
    fileSystem: "FAT32",
    totalBytes: 128 * 1024 ** 3,
    freeBytes: 86.5 * 1024 ** 3,
    removable: true,
  },
];

const entries: StorageEntry[] = [
  { name: "项目资料", path: "E:\\项目资料", isDir: true, size: 0, mtimeMs: NOW - 3600_000, kind: "folder" },
  { name: "照片备份", path: "E:\\照片备份", isDir: true, size: 0, mtimeMs: NOW - 7200_000, kind: "folder" },
  { name: "发布说明.pdf", path: "E:\\发布说明.pdf", isDir: false, size: 2_480_000, mtimeMs: NOW - 1800_000, kind: "doc" },
  { name: "封面图.png", path: "E:\\封面图.png", isDir: false, size: 1_120_000, mtimeMs: NOW - 900_000, kind: "image" },
  { name: "演示视频.mp4", path: "E:\\演示视频.mp4", isDir: false, size: 48_600_000, mtimeMs: NOW - 600_000, kind: "video" },
];

const state: ExternalStorageState = {
  config: { ...DEFAULT_CONFIG, showOnBar: true },
  platform: "win32",
  drives,
  activeDriveId: drives[0].id,
  currentPath: "E:\\",
  canGoUp: false,
  breadcrumbs: [{ name: "BackupUSB (E:)", path: "E:\\" }],
  entries,
  clipboard: null,
  pendingPrompt: null,
  busy: false,
  ejectingDriveId: null,
  canDragOut: true,
  notice: null,
  updatedAt: NOW,
};

export default {
  now: NOW,
  host: {
    calls: {
      getState: state,
      refresh: state,
    },
  },
  shots: [
    { slot: "island.page/v1", file: "page.png" },
    { slot: "island.collapsed/v1", file: "bar.png" },
  ],
};
