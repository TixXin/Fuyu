export type FileKind = "folder" | "image" | "video" | "audio" | "archive" | "text" | "file";

const EXTENSION_KINDS: Record<Exclude<FileKind, "folder" | "file">, string[]> = {
  image: ["png", "jpg", "jpeg", "gif", "webp", "bmp", "svg", "ico", "heic", "tif", "tiff"],
  video: ["mp4", "mov", "mkv", "avi", "webm", "wmv", "flv"],
  audio: ["mp3", "wav", "flac", "aac", "m4a", "ogg", "wma"],
  archive: ["zip", "rar", "7z", "tar", "gz", "bz2", "xz"],
  text: ["txt", "md", "pdf", "doc", "docx", "xls", "xlsx", "ppt", "pptx", "csv", "json", "log", "rtf"],
};

export function getFileKind(name: string, isDir: boolean): FileKind {
  if (isDir) return "folder";
  const dot = name.lastIndexOf(".");
  if (dot <= 0) return "file";
  const extension = name.slice(dot + 1).toLowerCase();
  const match = (Object.keys(EXTENSION_KINDS) as (keyof typeof EXTENSION_KINDS)[])
    .find((kind) => EXTENSION_KINDS[kind].includes(extension));
  return match ?? "file";
}

export function pathKey(path: string) {
  return path.replace(/\//g, "\\").toLowerCase();
}

export function getDropResult(
  paths: string[],
  before: { path: string }[],
  after: { id: string; path: string }[],
) {
  const dropped = new Set(paths.map(pathKey));
  const existing = new Set(before.map((item) => pathKey(item.path)));
  const ids = after.filter((item) => dropped.has(pathKey(item.path))).map((item) => item.id);
  const allExisting = ids.length > 0 && after
    .filter((item) => dropped.has(pathKey(item.path)))
    .every((item) => existing.has(pathKey(item.path)));
  return { ids, allExisting };
}

export function shouldAcceptFileDrop(enabled: boolean, expandOnDrop: boolean, mode: string, page: string) {
  return enabled && (expandOnDrop || (mode === "expanded" && page === "shelf"));
}

export type SpaceQuickLookInput = {
  supportsQuickLook: boolean;
  key: string;
  code?: string;
  altKey: boolean;
  ctrlKey: boolean;
  metaKey: boolean;
  shiftKey: boolean;
  menuOpen: boolean;
  editableTarget: boolean;
  selectedIds: readonly string[];
  anchorId: string | null;
};

export function quickLookTargetOnSpace(input: SpaceQuickLookInput): string | null {
  if (!input.supportsQuickLook || input.menuOpen || input.editableTarget) return null;
  if (input.altKey || input.ctrlKey || input.metaKey || input.shiftKey) return null;
  if (input.key !== " " && input.code !== "Space") return null;
  if (input.anchorId && input.selectedIds.includes(input.anchorId)) return input.anchorId;
  return input.selectedIds[0] ?? null;
}

const SIZE_UNITS =["B", "KB", "MB", "GB", "TB"];

export function formatFileSize(bytes: number) {
  if (!Number.isFinite(bytes) || bytes <= 0) return "0 B";
  let value = bytes;
  let unit = 0;
  while (value >= 1024 && unit < SIZE_UNITS.length - 1) {
    value /= 1024;
    unit += 1;
  }
  const digits = unit === 0 || value >= 10 ? 0 : 1;
  return `${value.toFixed(digits)} ${SIZE_UNITS[unit]}`;
}
