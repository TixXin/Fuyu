// eslint-disable-next-line fuyu/review-sensitive -- runs read-only git status and diff with argument array (no shell) inside a known session working directory
import { spawn } from "node:child_process";
import { closeSync, existsSync, lstatSync, openSync, readlinkSync, readSync, realpathSync, statSync } from "node:fs";
import { dirname, join, resolve, sep } from "node:path";
import { looksLikeBinaryBytes, parseCheckAttrFilterZ, parseFilterConfigNamesZ } from "./sessionGitParse.ts";
import {
  GIT_BINARY_PROBE_BYTES,
  GIT_MAX_CONFIG_BYTES,
  GIT_MAX_FILE_BYTES,
  GIT_MAX_STATUS_BYTES,
  GIT_TIMEOUT_MS,
  buildReadOnlyGitArgs,
  gitError,
  sanitizeGitEnv,
  type GitFileStatus,
  type ReadOnlyGitSubcommand,
} from "./sessionGitRules.ts";

export interface GitCommandOutcome {
  ok: boolean;
  code: number | null;
  stdout: string;
  stderr: string;
  truncated: boolean;
  timedOut: boolean;
  missing: boolean;
}

export type GitRunner = (
  cwd: string,
  subcommand: ReadOnlyGitSubcommand,
  args: readonly string[],
  options: { maxBytes: number; timeoutMs: number; disabledFilters?: readonly string[] },
) => Promise<GitCommandOutcome>;

export interface GitSessionLookup {
  agents?: {
    sessions(): Promise<{
      sessions?: {
        provider?: string;
        sessionId?: string;
        cwd?: string | null;
        remoteHost?: string | null;
      }[];
    }>;
  };
}

const DECODER = new TextDecoder("utf-8", { fatal: false });

function currentEnv(): Record<string, string | undefined> {
  const env = (globalThis as { process?: { env?: Record<string, string | undefined> } }).process?.env;
  return env ?? {};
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

export function assertPathInsideRepo(
  repoRootReal: string,
  relPath: string,
  options: { allowDeletedLeaf?: boolean } = {},
): { fullPath: string; exists: boolean; sizeBytes?: number } {
  const segments = relPath.split("/");
  let current = repoRootReal;
  for (let i = 0; i < segments.length; i += 1) {
    const isLeaf = i === segments.length - 1;
    current = join(current, segments[i]);
    let st: ReturnType<typeof lstatSync> | null = null;
    try {
      st = lstatSync(current);
    } catch {
      st = null;
    }
    if (!st) {
      if (isLeaf && options.allowDeletedLeaf) return { fullPath: current, exists: false };
      return { fullPath: current, exists: false };
    }
    if (st.isSymbolicLink()) {
      let targetReal: string;
      try {
        targetReal = realpathSync(current);
      } catch {
        let linkTarget = "";
        try {
          linkTarget = readlinkSync(current);
        } catch {
          throw gitError("FORBIDDEN", "symlink escapes repository root");
        }
        const resolvedTarget = resolve(dirname(current), linkTarget);
        if (!isInsideRoot(repoRootReal, resolvedTarget, false)) {
          throw gitError("FORBIDDEN", "symlink escapes repository root");
        }
        throw gitError("FORBIDDEN", "broken symlink cannot be read");
      }
      if (!isInsideRoot(repoRootReal, targetReal, false)) {
        throw gitError("FORBIDDEN", "symlink escapes repository root");
      }
      if (isLeaf) {
        const leafStat = statSync(targetReal);
        return { fullPath: targetReal, exists: true, sizeBytes: leafStat.size };
      }
      continue;
    }
    if (isLeaf) {
      const leafReal = realpathSync(current);
      if (!isInsideRoot(repoRootReal, leafReal, false)) {
        throw gitError("FORBIDDEN", "resolved path escapes repository root");
      }
      return { fullPath: leafReal, exists: true, sizeBytes: st.size };
    }
  }
  return { fullPath: current, exists: false };
}

function concatBytes(chunks: readonly Uint8Array[], total: number): Uint8Array {
  const out = new Uint8Array(total);
  let offset = 0;
  for (const chunk of chunks) {
    out.set(chunk, offset);
    offset += chunk.byteLength;
  }
  return out;
}

export function defaultGitRunner(
  cwd: string,
  subcommand: ReadOnlyGitSubcommand,
  rest: readonly string[],
  options: { maxBytes: number; timeoutMs: number; disabledFilters?: readonly string[] },
): Promise<GitCommandOutcome> {
  const args = buildReadOnlyGitArgs(subcommand, rest, { disabledFilters: options.disabledFilters });
  return new Promise((resolveRun) => {
    const outChunks: Uint8Array[] = [];
    const errChunks: Uint8Array[] = [];
    let outSize = 0;
    let errSize = 0;
    let truncated = false;
    let timedOut = false;
    let settled = false;

    const finish = (outcome: Partial<GitCommandOutcome>) => {
      if (settled) return;
      settled = true;
      resolveRun({
        ok: false,
        code: null,
        stdout: DECODER.decode(concatBytes(outChunks, outSize)),
        stderr: DECODER.decode(concatBytes(errChunks, errSize)),
        truncated,
        timedOut,
        missing: false,
        ...outcome,
      });
    };

    let child: ReturnType<typeof spawn>;
    try {
      child = spawn("git", args, {
        cwd,
        env: sanitizeGitEnv(currentEnv()),
        shell: false,
        windowsHide: true,
        stdio: ["ignore", "pipe", "pipe"],
        timeout: options.timeoutMs,
      });
    } catch {
      finish({ missing: true });
      return;
    }

    child.stdout?.on("data", (chunk: Uint8Array) => {
      if (truncated) return;
      const room = options.maxBytes - outSize;
      if (room <= 0) {
        truncated = true;
        child.kill();
        return;
      }
      if (chunk.byteLength > room) {
        outChunks.push(chunk.subarray(0, room));
        outSize += room;
        truncated = true;
        child.kill();
        return;
      }
      outChunks.push(chunk);
      outSize += chunk.byteLength;
    });

    child.stderr?.on("data", (chunk: Uint8Array) => {
      const room = 16_384 - errSize;
      if (room <= 0) return;
      const part = chunk.byteLength > room ? chunk.subarray(0, room) : chunk;
      errChunks.push(part);
      errSize += part.byteLength;
    });

    child.on("error", (error) => {
      finish({ missing: error.code === "ENOENT" });
    });

    child.on("close", (code, signal) => {
      if (signal && !truncated) timedOut = true;
      finish({
        ok: (code === 0 || truncated) && !timedOut,
        code,
        timedOut,
      });
    });
  });
}

export function readProbeBytes(fullPath: string): Uint8Array {
  const fd = openSync(fullPath, "r");
  try {
    const buf = new Uint8Array(GIT_BINARY_PROBE_BYTES);
    const read = readSync(fd, buf, 0, GIT_BINARY_PROBE_BYTES, 0);
    return buf.subarray(0, read);
  } finally {
    closeSync(fd);
  }
}

export async function resolveSessionRepo(
  services: GitSessionLookup,
  ref: { provider: string; sessionId: string },
  runner: GitRunner,
): Promise<{ cwdReal: string; repoRootReal: string } | null> {
  if (!services.agents) return null;
  const answer = await services.agents.sessions().catch(() => null);
  const entry = answer?.sessions?.find((item) => item.provider === ref.provider && item.sessionId === ref.sessionId);
  if (!entry || entry.remoteHost || typeof entry.cwd !== "string" || !entry.cwd.trim()) return null;
  const cwd = entry.cwd.trim();
  if (!existsSync(cwd)) return null;
  let cwdReal: string;
  try {
    if (!statSync(cwd).isDirectory()) return null;
    cwdReal = realpathSync(cwd);
  } catch {
    return null;
  }
  const top = await runner(cwdReal, "rev-parse", ["--show-toplevel"], {
    maxBytes: 16_384,
    timeoutMs: GIT_TIMEOUT_MS,
  });
  if (!top.ok) return null;
  const rawRoot = top.stdout.trim();
  if (!rawRoot || !existsSync(rawRoot)) return null;
  let repoRootReal: string;
  try {
    repoRootReal = realpathSync(rawRoot);
  } catch {
    return null;
  }
  if (!isInsideRoot(repoRootReal, cwdReal, true)) return null;
  return { cwdReal, repoRootReal };
}

export async function discoverDisabledFilters(
  repoRootReal: string,
  runner: GitRunner,
): Promise<{ ok: true; names: string[] } | { ok: false }> {
  const res = await runner(
    repoRootReal,
    "config",
    ["--includes", "--name-only", "--null", "--get-regexp", "^filter\\."],
    { maxBytes: GIT_MAX_CONFIG_BYTES, timeoutMs: GIT_TIMEOUT_MS },
  );
  if (res.missing || res.timedOut || res.truncated) return { ok: false };
  if (res.code === 1) {
    return res.stderr.trim() === "" ? { ok: true, names: [] } : { ok: false };
  }
  if (res.code !== 0) return { ok: false };
  return parseFilterConfigNamesZ(res.stdout);
}

const CHECK_ATTR_CHUNK_PATHS = 40;
const CHECK_ATTR_CHUNK_CHARS = 8_000;

export async function detectFilteredPaths(
  repoRootReal: string,
  relPaths: readonly string[],
  disabledFilters: readonly string[],
  runner: GitRunner,
): Promise<{ ok: true; filtered: Set<string> } | { ok: false }> {
  const filtered = new Set<string>();
  if (relPaths.length === 0) return { ok: true, filtered };
  let chunk: string[] = [];
  let chars = 0;
  const flush = async (): Promise<boolean> => {
    if (chunk.length === 0) return true;
    const batch = chunk;
    chunk = [];
    chars = 0;
    const res = await runner(repoRootReal, "check-attr", ["-z", "filter", "--", ...batch], {
      maxBytes: GIT_MAX_STATUS_BYTES,
      timeoutMs: GIT_TIMEOUT_MS,
      disabledFilters,
    });
    if (!res.ok || res.truncated) return false;
    for (const item of parseCheckAttrFilterZ(res.stdout)) filtered.add(item);
    return true;
  };
  for (const path of relPaths) {
    if (chunk.length >= CHECK_ATTR_CHUNK_PATHS || chars + path.length > CHECK_ATTR_CHUNK_CHARS) {
      if (!(await flush())) return { ok: false };
    }
    chunk.push(path);
    chars += path.length + 1;
  }
  if (!(await flush())) return { ok: false };
  return { ok: true, filtered };
}

export async function readDetachedSha(
  repoRootReal: string,
  runner: GitRunner,
  disabledFilters: readonly string[] = [],
): Promise<string> {
  const res = await runner(repoRootReal, "rev-parse", ["--short", "HEAD"], {
    maxBytes: 256,
    timeoutMs: GIT_TIMEOUT_MS,
    disabledFilters,
  });
  const sha = res.ok ? res.stdout.trim() : "";
  return sha || "HEAD";
}

export function inspectLocalFile(
  repoRootReal: string,
  relPath: string,
  status: GitFileStatus,
): { ok: true; fullPath: string; exists: boolean; sizeBytes?: number; binary: boolean; tooLarge: boolean } | { ok: false } {
  try {
    const checked = assertPathInsideRepo(repoRootReal, relPath, { allowDeletedLeaf: status === "deleted" });
    if (!checked.exists) return { ok: true, fullPath: checked.fullPath, exists: false, binary: false, tooLarge: false };
    const sizeBytes = checked.sizeBytes ?? 0;
    const tooLarge = sizeBytes > GIT_MAX_FILE_BYTES;
    const binary = !tooLarge && sizeBytes > 0 ? looksLikeBinaryBytes(readProbeBytes(checked.fullPath)) : false;
    return { ok: true, fullPath: checked.fullPath, exists: true, sizeBytes, binary, tooLarge };
  } catch {
    return { ok: false };
  }
}
