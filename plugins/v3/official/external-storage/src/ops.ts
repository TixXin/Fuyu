import { existsSync, lstatSync, readdirSync, realpathSync, renameSync, statSync } from "node:fs";
import { cp, rename, rm } from "node:fs/promises";
import { basename, dirname, extname, join, parse, relative, resolve, sep } from "node:path";
import type { ExternalStorageConfig } from "./config.ts";
import { listTree, removeCopied } from "./moveTree.ts";
import type { Breadcrumb, ClipboardItem, ExternalDrive, FileKind, StorageEntry } from "./types.ts";

const IGNORED_SYSTEM_NAMES = new Set([
  "system volume information",
  "$recycle.bin",
  "found.000",
  ".trashes",
  ".spotlight-v100",
  ".fseventsd",
  ".temporaryitems",
  ".ds_store",
]);

const IMAGE_EXT = new Set([".png", ".jpg", ".jpeg", ".webp", ".gif", ".bmp", ".svg", ".heic", ".avif"]);
const VIDEO_EXT = new Set([".mp4", ".mov", ".mkv", ".avi", ".webm", ".m4v", ".wmv"]);
const AUDIO_EXT = new Set([".mp3", ".wav", ".flac", ".aac", ".m4a", ".ogg", ".opus"]);
const ARCHIVE_EXT = new Set([".zip", ".rar", ".7z", ".tar", ".gz", ".xz", ".bz2", ".dmg", ".iso"]);
const DOC_EXT = new Set([".pdf", ".doc", ".docx", ".xls", ".xlsx", ".ppt", ".pptx", ".txt", ".md", ".csv", ".json"]);

function normalizeForCompare(target: string, caseInsensitive: boolean): string {
  const full = resolve(target);
  const trimmed = full.length > 3 && (full.endsWith("\\") || full.endsWith("/")) ? full.slice(0, -1) : full;
  return caseInsensitive ? trimmed.toLowerCase() : trimmed;
}

export function isInsideRoot(targetPath: string, rootPath: string, platform: string = process.platform): boolean {
  const ci = platform === "win32";
  const target = normalizeForCompare(targetPath, ci);
  const root = normalizeForCompare(rootPath, ci);
  if (target === root) return true;
  const prefix = root.endsWith("\\") || root.endsWith("/") ? root : `${root}${sep}`;
  return target.startsWith(prefix);
}

export function findOwningDrive(
  targetPath: string,
  drives: readonly ExternalDrive[],
  platform: string = process.platform,
): ExternalDrive | null {
  for (const drive of drives) {
    if (isInsideRoot(targetPath, drive.root, platform)) return drive;
  }
  return null;
}

function requireReallyInside(dir: string, drive: ExternalDrive, platform: string): void {
  const real = realpathSync(dir);
  const root = realpathSync(resolve(drive.root));
  if (!isInsideRoot(real, root, platform) || statSync(real).dev !== statSync(root).dev) throw new Error("outside-drive");
}

function requireOwnEntry(targetPath: string, drives: readonly ExternalDrive[], platform: string): { full: string; drive: ExternalDrive } {
  const drive = findOwningDrive(targetPath, drives, platform);
  if (!drive) throw new Error("outside-drive");
  const full = resolve(targetPath);
  if (normalizeForCompare(full, platform === "win32") === normalizeForCompare(drive.root, platform === "win32")) {
    throw new Error("cannot-modify-root");
  }
  if (!lstatSync(full, { throwIfNoEntry: false })) throw new Error("not-found");
  requireReallyInside(dirname(full), drive, platform);
  return { full, drive };
}

export function classifyKind(name: string, isDir: boolean): FileKind {
  if (isDir) return "folder";
  const ext = extname(name).toLowerCase();
  if (IMAGE_EXT.has(ext)) return "image";
  if (VIDEO_EXT.has(ext)) return "video";
  if (AUDIO_EXT.has(ext)) return "audio";
  if (ARCHIVE_EXT.has(ext)) return "archive";
  if (DOC_EXT.has(ext)) return "doc";
  return "file";
}

export function isHiddenEntry(name: string): boolean {
  const lower = name.toLowerCase();
  if (IGNORED_SYSTEM_NAMES.has(lower)) return true;
  return name.startsWith(".") || name.startsWith("$");
}

export function buildBreadcrumbs(drive: ExternalDrive, currentPath: string): Breadcrumb[] {
  const root = resolve(drive.root);
  const current = resolve(currentPath);
  const crumbs: Breadcrumb[] = [{ name: drive.name, path: root }];
  const rel = relative(root, current);
  if (!rel || rel.startsWith("..")) return crumbs;
  const parts = rel.split(/[\\/]+/).filter(Boolean);
  let cursor = root;
  for (const part of parts) {
    cursor = join(cursor, part);
    crumbs.push({ name: part, path: cursor });
  }
  return crumbs;
}

export function listDirectory(
  drive: ExternalDrive,
  dirPath: string,
  config: Pick<ExternalStorageConfig, "showHidden" | "sortBy">,
  platform: string = process.platform,
): { entries: StorageEntry[]; currentPath: string; canGoUp: boolean; breadcrumbs: Breadcrumb[] } {
  const resolved = isInsideRoot(dirPath, drive.root, platform) ? resolve(dirPath) : resolve(drive.root);
  const root = resolve(drive.root);
  const raw = readdirSync(resolved, { withFileTypes: true });
  const entries: StorageEntry[] = [];
  for (const dirent of raw) {
    if (!config.showHidden && isHiddenEntry(dirent.name)) continue;
    const full = join(resolved, dirent.name);
    let size = 0;
    let mtimeMs = 0;
    let isDir = dirent.isDirectory();
    try {
      const st = statSync(full);
      isDir = st.isDirectory();
      size = isDir ? 0 : st.size;
      mtimeMs = st.mtimeMs;
    } catch {
      continue;
    }
    entries.push({
      name: dirent.name,
      path: full,
      isDir,
      size,
      mtimeMs,
      kind: classifyKind(dirent.name, isDir),
    });
  }
  entries.sort((a, b) => {
    if (a.isDir !== b.isDir) return a.isDir ? -1 : 1;
    if (config.sortBy === "mtime") return b.mtimeMs - a.mtimeMs || a.name.localeCompare(b.name);
    if (config.sortBy === "size") return b.size - a.size || a.name.localeCompare(b.name);
    return a.name.localeCompare(b.name, undefined, { numeric: true, sensitivity: "base" });
  });
  const canGoUp = normalizeForCompare(resolved, platform === "win32") !== normalizeForCompare(root, platform === "win32");
  return {
    entries,
    currentPath: resolved,
    canGoUp,
    breadcrumbs: buildBreadcrumbs(drive, resolved),
  };
}

export function validateNewName(name: string): string {
  const clean = name.trim();
  if (!clean || clean === "." || clean === "..") throw new Error("invalid-name");
  if (/[\\/:*?"<>|]/.test(clean) || /\p{Cc}/u.test(clean)) throw new Error("invalid-name");
  return clean;
}

export function renameEntryOnDisk(
  targetPath: string,
  newName: string,
  drives: readonly ExternalDrive[],
  platform: string = process.platform,
): string {
  const { full, drive } = requireOwnEntry(targetPath, drives, platform);
  const clean = validateNewName(newName);
  const nextPath = join(dirname(full), clean);
  if (!isInsideRoot(nextPath, drive.root, platform)) throw new Error("outside-drive");
  if (full === nextPath) return nextPath;
  if (existsSync(nextPath) && !isSameEntry(full, nextPath)) throw new Error("already-exists");
  renameSync(full, nextPath);
  return nextPath;
}

function isSameEntry(a: string, b: string): boolean {
  if (a.toLowerCase() !== b.toLowerCase()) return false;
  const [left, right] = [statSync(a), statSync(b)];
  return left.ino === right.ino && left.dev === right.dev;
}

async function copyAll(src: string, target: string, verbatimSymlinks = false): Promise<void> {
  try {
    await cp(src, target, { recursive: true, force: false, errorOnExist: true, preserveTimestamps: true, verbatimSymlinks });
  } catch (error) {
    if (!String((error as { code?: string } | null)?.code).includes("EEXIST")) await rm(target, { recursive: true, force: true }).catch(() => undefined);
    throw error;
  }
}

function uniqueDestPath(destDir: string, fileName: string, isDir: boolean): string {
  const initial = join(destDir, fileName);
  if (!existsSync(initial)) return initial;
  const parsed = isDir ? { name: fileName, ext: "" } : parse(fileName);
  for (let i = 1; i <= 999; i += 1) {
    const candidate = join(destDir, `${parsed.name} (${i})${parsed.ext}`);
    if (!existsSync(candidate)) return candidate;
  }
  throw new Error("already-exists");
}

export async function pasteEntryOnDisk(
  clipboard: ClipboardItem,
  destDir: string,
  drives: readonly ExternalDrive[],
  platform: string = process.platform,
): Promise<{ path: string; left: number }> {
  const srcDrive = findOwningDrive(clipboard.path, drives, platform);
  const destDrive = findOwningDrive(destDir, drives, platform);
  if (!srcDrive || !destDrive) throw new Error("outside-drive");
  const src = resolve(clipboard.path);
  const dir = resolve(destDir);
  if (!lstatSync(src, { throwIfNoEntry: false })) throw new Error("not-found");
  requireReallyInside(dir, destDrive, platform);
  const real = join(realpathSync(dirname(src)), basename(src));
  if (clipboard.isDir && (isInsideRoot(dir, src, platform) || isInsideRoot(realpathSync(dir), real, platform))) throw new Error("into-self");
  const base = basename(src);
  if (clipboard.mode === "cut") {
    requireOwnEntry(src, drives, platform);
    const directDest = join(dir, base);
    if (normalizeForCompare(src, platform === "win32") === normalizeForCompare(directDest, platform === "win32")) return { path: src, left: 0 };
    const target = uniqueDestPath(dir, base, clipboard.isDir);
    try {
      await rename(src, target);
    } catch (error) {
      const code = (error as { code?: string } | null)?.code;
      if (code !== "EXDEV") throw error;
      const device = statSync(dirname(src)).dev;
      const listed = await listTree(src, device);
      await copyAll(src, target, true);
      return { path: target, left: await removeCopied(src, target, listed, device) };
    }
    return { path: target, left: 0 };
  }
  const target = uniqueDestPath(dir, base, clipboard.isDir);
  await copyAll(src, target);
  return { path: target, left: 0 };
}

export async function deleteEntryOnDisk(
  targetPath: string,
  drives: readonly ExternalDrive[],
  platform: string = process.platform,
): Promise<void> {
  const { full } = requireOwnEntry(targetPath, drives, platform);
  await listTree(full, statSync(dirname(full)).dev);
  await rm(full, { recursive: true, force: false });
}

export function openSpec(targetPath: string, platform: string, reveal: boolean): { command: string; args: string[]; verbatim?: boolean } | null {
  if (platform === "win32") {
    return reveal
      ? { command: "explorer.exe", args: [`/select,${targetPath}`] }
      : { command: "explorer.exe", args: [`"${targetPath}"`], verbatim: true };
  }
  if (platform === "darwin") {
    return reveal ? { command: "open", args: ["-R", targetPath] } : { command: "open", args: [targetPath] };
  }
  return null;
}
