import { existsSync, lstatSync, realpathSync, statSync } from "node:fs";
import { dirname, join, resolve } from "node:path";
import type { GitRunner, GitSessionLookup } from "./sessionGitExec.ts";
import { isInsideRoot } from "./sessionGitFs.ts";
import { parseCheckAttrFilterZ, parseFilterConfigNamesZ } from "./sessionGitParse.ts";
import { GIT_MAX_CONFIG_BYTES, GIT_MAX_STATUS_BYTES, GIT_TIMEOUT_MS } from "./sessionGitRules.ts";

function isWindows(): boolean {
  const platform = (globalThis as { process?: { platform?: string } }).process?.platform;
  return platform === "win32";
}

function sameRealPath(left: string, right: string): boolean {
  const a = resolve(left);
  const b = resolve(right);
  return isWindows() ? a.toLowerCase() === b.toLowerCase() : a === b;
}

export function findPlainGitRoot(cwdReal: string): string | null {
  let current = cwdReal;
  for (let depth = 0; depth < 64; depth += 1) {
    let entry: ReturnType<typeof lstatSync> | null = null;
    try {
      entry = lstatSync(join(current, ".git"));
    } catch {
      entry = null;
    }
    if (entry) return entry.isDirectory() && !entry.isSymbolicLink() ? current : null;
    const parent = dirname(current);
    if (parent === current) return null;
    current = parent;
  }
  return null;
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
  const walkedRoot = findPlainGitRoot(cwdReal);
  if (!walkedRoot) return null;
  let walkedReal: string;
  try {
    walkedReal = realpathSync(walkedRoot);
  } catch {
    return null;
  }
  const probe = await runner(walkedReal, "rev-parse", ["--show-toplevel", "--absolute-git-dir"], {
    maxBytes: 16_384,
    timeoutMs: GIT_TIMEOUT_MS,
  });
  if (!probe.ok) return null;
  const lines = probe.stdout.split("\n").map((line) => line.replace(/\r$/, "")).filter(Boolean);
  if (lines.length !== 2) return null;
  let toplevelReal: string;
  let gitDirReal: string;
  try {
    toplevelReal = realpathSync(lines[0]);
    gitDirReal = realpathSync(lines[1]);
  } catch {
    return null;
  }
  if (!sameRealPath(toplevelReal, walkedReal)) return null;
  if (!sameRealPath(gitDirReal, join(walkedReal, ".git"))) return null;
  if (!isInsideRoot(walkedReal, cwdReal, true)) return null;
  const worktree = await runner(walkedReal, "config", ["--get", "core.worktree"], {
    maxBytes: 16_384,
    timeoutMs: GIT_TIMEOUT_MS,
  });
  if (worktree.missing || worktree.timedOut || worktree.code !== 1 || worktree.stdout.trim() !== "") return null;
  return { cwdReal, repoRootReal: walkedReal };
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
