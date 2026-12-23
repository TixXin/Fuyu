import { lstat, readdir } from "node:fs/promises";
import type { Stats } from "node:fs";
import { join } from "node:path";

export interface ListedEntry {
  path: string;
  kind: "dir" | "file" | "link" | "other";
  size: number;
  mtimeMs: number;
}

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
