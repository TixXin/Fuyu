import { chmod, lstat, open, readdir, readlink, rmdir, stat, unlink } from "node:fs/promises";
import type { Stats } from "node:fs";
import { dirname, join } from "node:path";

export interface ListedEntry {
  path: string;
  kind: "dir" | "file" | "link" | "other";
  size: number;
  mtimeMs: number;
}

const AT_ONCE = 8;

function kindOf(stats: Stats): ListedEntry["kind"] {
  if (stats.isSymbolicLink()) return "link";
  if (stats.isDirectory()) return "dir";
  return stats.isFile() ? "file" : "other";
}

export async function listTree(root: string, device: number): Promise<ListedEntry[]> {
  const listed: ListedEntry[] = [];
  const waiting = [""];
  while (waiting.length > 0) {
    const path = waiting.pop() as string;
    const full = join(root, path);
    const stats = await lstat(full);
    const kind = kindOf(stats);
    if (kind === "dir" && stats.dev !== device) throw new Error("outside-drive");
    listed.push({ path, kind, size: stats.size, mtimeMs: stats.mtimeMs });
    if (kind !== "dir") continue;
    for (const name of await readdir(full)) waiting.push(join(path, name));
  }
  return listed;
}

async function flush(path: string): Promise<void> {
  const sync = async () => {
    const handle = await open(path, "r+");
    try {
      await handle.sync();
    } finally {
      await handle.close();
    }
  };
  try {
    await sync();
  } catch (error) {
    const code = (error as { code?: string } | null)?.code;
    if (code !== "EPERM" && code !== "EACCES") throw error;
    const { mode } = await lstat(path);
    await chmod(path, mode | 0o200);
    try {
      await sync();
    } finally {
      await chmod(path, mode);
    }
  }
}

async function removeOne(from: string, to: string, entry: ListedEntry): Promise<boolean> {
  if (entry.kind === "link") {
    if ((await readlink(from)) !== (await readlink(to))) return false;
    await unlink(from);
    return true;
  }
  const copied = await lstat(to);
  if (entry.kind !== "file" || !copied.isFile() || copied.size !== entry.size) return false;
  await flush(to);
  const now = await lstat(from);
  if (now.isFile() && now.size === entry.size && now.mtimeMs === entry.mtimeMs) {
    await unlink(from);
    return true;
  }
  return false;
}

async function removeEmptyDir(path: string): Promise<void> {
  try {
    await rmdir(path);
  } catch (error) {
    if ((error as { code?: string } | null)?.code !== "EPERM") throw error;
    await chmod(path, 0o777);
    await rmdir(path);
  }
}

async function isGone(path: string, device: number): Promise<boolean> {
  try {
    await lstat(path);
    return false;
  } catch (error) {
    if ((error as { code?: string } | null)?.code !== "ENOENT") return false;
  }
  return stat(dirname(path)).then(
    (parent) => parent.dev === device,
    () => false,
  );
}

async function countLeft(source: string, device: number, unmoved: number): Promise<number> {
  if (await isGone(source, device)) return 0;
  const left = await listTree(source, device).then(
    (entries) => entries.filter((entry) => entry.kind !== "dir").length,
    () => unmoved,
  );
  return Math.max(1, left);
}

export async function removeCopied(source: string, target: string, listed: readonly ListedEntry[], device: number): Promise<number> {
  const items = listed.filter((entry) => entry.kind !== "dir");
  let unmoved = items.length;
  for (let start = 0; start < items.length; start += AT_ONCE) {
    const moved = await Promise.all(
      items.slice(start, start + AT_ONCE).map((entry) => removeOne(join(source, entry.path), join(target, entry.path), entry).catch(() => false)),
    );
    unmoved -= moved.filter(Boolean).length;
  }
  for (const entry of listed.filter((item) => item.kind === "dir").reverse()) {
    await removeEmptyDir(join(source, entry.path)).catch(() => undefined);
  }
  return countLeft(source, device, unmoved);
}
