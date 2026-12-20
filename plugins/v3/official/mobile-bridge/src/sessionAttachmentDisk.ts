import { existsSync, readdirSync, rmdirSync, rmSync, statSync } from "node:fs";
import { join, resolve, sep } from "node:path";
import { attachmentError } from "./sessionAttachmentRules.ts";

export const PART_PREFIX = ".part-";

export interface DiskEntry {
  path: string;
  dir: string;
  size: number;
  mtimeMs: number;
}

export function quietly(run: () => void): void {
  try {
    run();
  } catch {
    return;
  }
}

export function assertInsideRoot(rootDir: string, candidate: string): string {
  const resolvedRoot = resolve(rootDir);
  const resolvedPath = resolve(candidate);
  if (!resolvedPath.startsWith(`${resolvedRoot}${sep}`)) {
    throw attachmentError("BAD_PARAMS", "resolved attachment path escapes root directory");
  }
  return resolvedPath;
}

export function cleanOrphanParts(rootDir: string): void {
  quietly(() => {
    if (!existsSync(rootDir)) return;
    for (const name of readdirSync(rootDir)) {
      const entryPath = join(rootDir, name);
      if (name.startsWith(PART_PREFIX)) {
        rmSync(entryPath, { force: true });
        continue;
      }
      quietly(() => {
        if (!statSync(entryPath).isDirectory()) return;
        for (const child of readdirSync(entryPath)) {
          if (child.startsWith(PART_PREFIX)) rmSync(join(entryPath, child), { force: true });
        }
      });
    }
  });
}

export function listDiskFiles(rootDir: string): DiskEntry[] {
  const out: DiskEntry[] = [];
  quietly(() => {
    if (!existsSync(rootDir)) return;
    for (const sub of readdirSync(rootDir)) {
      const dirPath = join(rootDir, sub);
      quietly(() => {
        if (!statSync(dirPath).isDirectory()) return;
        for (const file of readdirSync(dirPath)) {
          if (file.startsWith(PART_PREFIX)) continue;
          const full = join(dirPath, file);
          quietly(() => {
            const st = statSync(full);
            if (!st.isDirectory()) out.push({ path: full, dir: dirPath, size: st.size, mtimeMs: st.mtimeMs });
          });
        }
      });
    }
  });
  return out;
}

export function removeEmptyDirs(rootDir: string): void {
  quietly(() => {
    if (!existsSync(rootDir)) return;
    for (const sub of readdirSync(rootDir)) {
      const dirPath = join(rootDir, sub);
      quietly(() => {
        if (statSync(dirPath).isDirectory() && readdirSync(dirPath).length === 0) rmdirSync(dirPath);
      });
    }
  });
}
