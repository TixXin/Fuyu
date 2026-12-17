import { closeSync, constants, fstatSync, lstatSync, openSync, readSync, realpathSync, type BigIntStats } from "node:fs";
import { join, relative, resolve, sep } from "node:path";
import { looksLikeBinaryBytes } from "./sessionGitParse.ts";
import { GIT_BINARY_PROBE_BYTES, GIT_MAX_FILE_BYTES, gitError, isSensitiveFilePath } from "./sessionGitRules.ts";

export interface RepoPathInfo {
  kind: "missing" | "symlink" | "file" | "other";
  fullPath: string;
  sizeBytes?: number;
  realRel?: string;
}

function isWindows(): boolean {
  const platform = (globalThis as { process?: { platform?: string } }).process?.platform;
  return platform === "win32";
}

function normalizePathForCompare(value: string): string {
  const resolved = resolve(value);
  return isWindows() ? resolved.toLowerCase() : resolved;
}

export function isInsideRoot(rootReal: string, candidateReal: string, allowEqual = false): boolean {
  const rootNorm = normalizePathForCompare(rootReal);
  const candNorm = normalizePathForCompare(candidateReal);
  if (allowEqual && candNorm === rootNorm) return true;
  const prefix = rootNorm.endsWith(sep) ? rootNorm : `${rootNorm}${sep}`;
  return candNorm.startsWith(prefix);
}

function lstatOrNull(path: string): BigIntStats | null {
  try {
    return lstatSync(path, { bigint: true });
  } catch {
    return null;
  }
}

function verifyRealPath(rootReal: string, fullPath: string): string {
  let real: string;
  try {
    real = realpathSync(fullPath);
  } catch {
    throw gitError("FORBIDDEN", "path cannot be resolved");
  }
  if (!isInsideRoot(rootReal, real, false)) throw gitError("FORBIDDEN", "resolved path escapes repository root");
  const realRel = relative(rootReal, real).split(sep).join("/");
  if (realRel.split("/").some((segment) => segment.toLowerCase() === ".git")) {
    throw gitError("FORBIDDEN", "git metadata paths are not allowed");
  }
  return realRel;
}

export function inspectRepoPath(rootReal: string, relPath: string): RepoPathInfo {
  const segments = relPath.split("/");
  let current = rootReal;
  for (let i = 0; i < segments.length; i += 1) {
    const isLeaf = i === segments.length - 1;
    current = join(current, segments[i]);
    const st = lstatOrNull(current);
    if (!st) return { kind: "missing", fullPath: current };
    if (st.isSymbolicLink()) {
      if (isLeaf) return { kind: "symlink", fullPath: current };
      throw gitError("FORBIDDEN", "symlinked directories are not allowed");
    }
    if (isLeaf) {
      if (!st.isFile()) return { kind: "other", fullPath: current };
      if (st.nlink > 1n) return { kind: "symlink", fullPath: current };
      return { kind: "file", fullPath: current, sizeBytes: Number(st.size), realRel: verifyRealPath(rootReal, current) };
    }
    if (!st.isDirectory()) return { kind: "missing", fullPath: current };
  }
  return { kind: "missing", fullPath: current };
}

const UTF8 = new TextDecoder("utf-8", { fatal: false, ignoreBOM: true });

export function decodeUtf8(bytes: Uint8Array): string {
  return UTF8.decode(bytes);
}

export function isSensitiveRepoPath(relPath: string, info: RepoPathInfo | null, oldPath?: string): boolean {
  if (isSensitiveFilePath(relPath)) return true;
  if (oldPath && isSensitiveFilePath(oldPath)) return true;
  return Boolean(info?.realRel && isSensitiveFilePath(info.realRel));
}

function sameFile(before: BigIntStats, after: BigIntStats): boolean {
  if (!after.isFile() || before.dev !== after.dev || before.ino !== after.ino) return false;
  if (before.ino === 0n) return before.size === after.size && before.mtimeNs === after.mtimeNs;
  return true;
}

function noFollowFlags(): number {
  const flags = constants as unknown as Record<string, number | undefined>;
  return constants.O_RDONLY | (flags.O_NOFOLLOW ?? 0) | (flags.O_NONBLOCK ?? 0);
}

export function readRepoFile(
  rootReal: string,
  relPath: string,
  maxBytes: number = GIT_MAX_FILE_BYTES,
): { bytes: Uint8Array; sizeBytes: number; truncated: boolean } | null {
  const info = inspectRepoPath(rootReal, relPath);
  if (info.kind !== "file") return null;
  const before = lstatOrNull(info.fullPath);
  if (!before || !before.isFile()) return null;
  let fd: number;
  try {
    fd = openSync(info.fullPath, noFollowFlags());
  } catch {
    return null;
  }
  try {
    const opened = fstatSync(fd, { bigint: true });
    if (!sameFile(before, opened)) return null;
    const sizeBytes = Number(opened.size);
    const want = Math.min(sizeBytes, maxBytes);
    const buffer = new Uint8Array(want);
    let filled = 0;
    while (filled < want) {
      const got = readSync(fd, buffer, filled, want - filled, filled);
      if (got <= 0) break;
      filled += got;
    }
    const again = inspectRepoPath(rootReal, relPath);
    const afterStat = lstatOrNull(info.fullPath);
    if (again.kind !== "file" || !afterStat || !sameFile(opened, afterStat)) return null;
    return { bytes: buffer.subarray(0, filled), sizeBytes, truncated: sizeBytes > filled };
  } catch (error) {
    if ((error as { code?: string }).code === "FORBIDDEN") throw error;
    return null;
  } finally {
    closeSync(fd);
  }
}

export type LocalFileInfo =
  | {
      ok: true;
      info: RepoPathInfo;
      exists: boolean;
      symlink: boolean;
      sizeBytes?: number;
      binary: boolean;
      tooLarge: boolean;
    }
  | { ok: false };

export function inspectLocalFile(repoRootReal: string, relPath: string): LocalFileInfo {
  try {
    const info = inspectRepoPath(repoRootReal, relPath);
    if (info.kind === "other") return { ok: false };
    if (info.kind === "missing") return { ok: true, info, exists: false, symlink: false, binary: false, tooLarge: false };
    if (info.kind === "symlink") return { ok: true, info, exists: true, symlink: true, binary: false, tooLarge: false };
    const sizeBytes = info.sizeBytes ?? 0;
    const tooLarge = sizeBytes > GIT_MAX_FILE_BYTES;
    let binary = false;
    if (!tooLarge && sizeBytes > 0) {
      const probe = readRepoFile(repoRootReal, relPath, GIT_BINARY_PROBE_BYTES);
      if (!probe) return { ok: false };
      binary = looksLikeBinaryBytes(probe.bytes);
    }
    return { ok: true, info, exists: true, symlink: false, sizeBytes, binary, tooLarge };
  } catch {
    return { ok: false };
  }
}
