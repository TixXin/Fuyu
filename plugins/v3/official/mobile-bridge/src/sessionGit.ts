import { integer, sessionRef } from "./model.ts";
import { defaultGitRunner, type GitRunner, type GitSessionLookup } from "./sessionGitExec.ts";
import { runInGitGate } from "./sessionGitQueue.ts";
import { isUntrackedTextPath } from "./sessionGitTextTypes.ts";
import {
  decodeUtf8,
  inspectLocalFile,
  inspectRepoPath,
  isSensitiveRepoPath,
  readRepoFile,
  type LocalFileInfo,
} from "./sessionGitFs.ts";
import { detectFilteredPaths, discoverDisabledFilters, readDetachedSha, resolveSessionRepo } from "./sessionGitRepo.ts";
import {
  countLinesInText,
  looksLikeBinaryBytes,
  parseNumstatZ,
  parsePorcelainZ,
  parseUnifiedDiff,
  sliceDiffLines,
} from "./sessionGitParse.ts";
import {
  GIT_DIFF_DEFAULT_LINES,
  GIT_DIFF_MAX_LINES,
  GIT_MAX_DIFF_BYTES,
  GIT_MAX_FILE_BYTES,
  GIT_MAX_FILES,
  GIT_MAX_STATUS_BYTES,
  GIT_TIMEOUT_MS,
  gitError,
  validateRelativeRepoPath,
  type GitChangedFile,
  type GitDiffLine,
  type SessionGitDiffAnswer,
  type SessionGitStatusAnswer,
} from "./sessionGitRules.ts";

export function readSessionGitStatus(
  services: GitSessionLookup,
  params: Record<string, unknown>,
  runner: GitRunner = defaultGitRunner,
): Promise<SessionGitStatusAnswer> {
  return runInGitGate(() => collectSessionGitStatus(services, params, runner));
}

export function readSessionGitDiff(
  services: GitSessionLookup,
  params: Record<string, unknown>,
  runner: GitRunner = defaultGitRunner,
): Promise<SessionGitDiffAnswer> {
  return runInGitGate(() => collectSessionGitDiff(services, params, runner));
}

async function collectSessionGitStatus(
  services: GitSessionLookup,
  params: Record<string, unknown>,
  runner: GitRunner,
): Promise<SessionGitStatusAnswer> {
  const ref = sessionRef(params);
  const empty: SessionGitStatusAnswer = {
    provider: ref.provider,
    sessionId: ref.sessionId,
    isGitRepo: false,
    files: [],
    totalFiles: 0,
    totalAdded: 0,
    totalRemoved: 0,
  };
  const resolved = await resolveSessionRepo(services, ref, runner);
  if (!resolved) return empty;
  const { repoRootReal } = resolved;

  const filterScan = await discoverDisabledFilters(repoRootReal, runner);
  if (!filterScan.ok) return empty;
  const disabledFilters = filterScan.names;

  const statusRes = await runner(repoRootReal, "status", ["--porcelain=v1", "-b", "-z", "--untracked-files=all"], {
    maxBytes: GIT_MAX_STATUS_BYTES,
    timeoutMs: GIT_TIMEOUT_MS,
    disabledFilters,
  });
  if (!statusRes.ok) return empty;
  const parsed = parsePorcelainZ(statusRes.stdout, { truncated: statusRes.truncated });
  const branch = parsed.detached ? await readDetachedSha(repoRootReal, runner, disabledFilters) : parsed.branch;

  const numstatArgs = parsed.unborn ? ["--cached", "--numstat", "-z"] : ["HEAD", "--numstat", "-z"];
  const numstatRes = await runner(repoRootReal, "diff", numstatArgs, {
    maxBytes: GIT_MAX_STATUS_BYTES,
    timeoutMs: GIT_TIMEOUT_MS,
    disabledFilters,
  });
  const numstats = numstatRes.ok ? parseNumstatZ(numstatRes.stdout) : new Map();

  const candidates: { item: (typeof parsed.entries)[number]; local: Extract<LocalFileInfo, { ok: true }> }[] = [];
  let validCount = 0;

  for (const item of parsed.entries) {
    try {
      validateRelativeRepoPath(item.path);
      if (item.oldPath) validateRelativeRepoPath(item.oldPath);
    } catch {
      continue;
    }
    const local = inspectLocalFile(repoRootReal, item.path);
    if (!local.ok) continue;
    validCount += 1;
    if (candidates.length >= GIT_MAX_FILES) continue;
    candidates.push({ item, local });
  }

  const attrScan = await detectFilteredPaths(
    repoRootReal,
    candidates.map((c) => c.item.path),
    disabledFilters,
    runner,
  );
  if (!attrScan.ok) return empty;
  const filteredPaths = attrScan.filtered;

  const files: GitChangedFile[] = [];
  let totalAdded = 0;
  let totalRemoved = 0;

  for (const { item, local } of candidates) {
    const sensitive = isSensitiveRepoPath(item.path, local.info, item.oldPath);
    const filtered = filteredPaths.has(item.path);
    const stat = numstats.get(item.path);
    const binary = Boolean(stat?.binary || local.binary);
    let added: number | null = stat ? stat.added : null;
    let removed: number | null = stat ? stat.removed : null;

    if (item.status === "untracked" && local.exists && !filtered) {
      const readable = !local.symlink && !local.tooLarge && !local.binary && (sensitive || isUntrackedTextPath(item.path));
      const content = readable ? readRepoFile(repoRootReal, item.path) : null;
      added = content ? countLinesInText(decodeUtf8(content.bytes)) : null;
      removed = content ? 0 : null;
    }
    if (binary || filtered || local.symlink) {
      added = null;
      removed = null;
    }
    if (typeof added === "number") totalAdded += added;
    if (typeof removed === "number") totalRemoved += removed;

    files.push({
      path: item.path,
      ...(item.oldPath ? { oldPath: item.oldPath } : {}),
      status: item.status,
      ...(item.staged ? { staged: true } : {}),
      ...(item.unstaged ? { unstaged: true } : {}),
      added,
      removed,
      ...(binary ? { binary: true } : {}),
      ...(sensitive ? { sensitive: true } : {}),
      ...(local.tooLarge ? { tooLarge: true } : {}),
      ...(filtered ? { filtered: true } : {}),
      ...(typeof local.sizeBytes === "number" ? { sizeBytes: local.sizeBytes } : {}),
    });
  }

  const truncated = statusRes.truncated || validCount > GIT_MAX_FILES;
  return {
    provider: ref.provider,
    sessionId: ref.sessionId,
    isGitRepo: true,
    ...(branch ? { branch } : {}),
    ...(parsed.detached ? { detached: true } : {}),
    files,
    totalFiles: validCount,
    ...(truncated ? { truncated: true } : {}),
    totalAdded,
    totalRemoved,
  };
}

function blockedAnswer(
  ref: { provider: string; sessionId: string },
  path: string,
  blocked: NonNullable<SessionGitDiffAnswer["blocked"]>,
  extra: Partial<SessionGitDiffAnswer> = {},
): SessionGitDiffAnswer {
  return {
    provider: ref.provider,
    sessionId: ref.sessionId,
    path,
    blocked,
    lines: [],
    cursor: 0,
    nextCursor: null,
    hasMore: false,
    totalLines: 0,
    ...extra,
  };
}

async function collectSessionGitDiff(
  services: GitSessionLookup,
  params: Record<string, unknown>,
  runner: GitRunner,
): Promise<SessionGitDiffAnswer> {
  const ref = sessionRef(params);
  const relPath = validateRelativeRepoPath(params.path);
  const cursor = integer(params, "cursor", 0, 1_000_000, true) ?? 0;
  const maxLines = integer(params, "maxLines", 1, GIT_DIFF_MAX_LINES, true) ?? GIT_DIFF_DEFAULT_LINES;

  const resolved = await resolveSessionRepo(services, ref, runner);
  if (!resolved) return blockedAnswer(ref, relPath, "not-repo");
  const { repoRootReal } = resolved;

  const filterScan = await discoverDisabledFilters(repoRootReal, runner);
  if (!filterScan.ok) throw gitError("GIT_FAILED", "could not inspect repository filter configuration");
  const disabledFilters = filterScan.names;

  const checked = inspectRepoPath(repoRootReal, relPath);

  const statusRes = await runner(repoRootReal, "status", ["--porcelain=v1", "-b", "-z", "--untracked-files=all"], {
    maxBytes: GIT_MAX_STATUS_BYTES,
    timeoutMs: GIT_TIMEOUT_MS,
    disabledFilters,
  });
  if (!statusRes.ok) throw gitError("GIT_FAILED", "could not inspect repository status");
  const parsed = parsePorcelainZ(statusRes.stdout, { truncated: statusRes.truncated });
  const entry = parsed.entries.find((item) => item.path === relPath);
  if (!entry) throw gitError("FORBIDDEN", "file is not modified in git");

  const attrScan = await detectFilteredPaths(repoRootReal, [relPath], disabledFilters, runner);
  if (!attrScan.ok) throw gitError("GIT_FAILED", "could not inspect git attributes");
  const filtered = attrScan.filtered.has(relPath);

  const sensitive = isSensitiveRepoPath(relPath, checked, entry.oldPath);
  if (filtered && !sensitive) {
    return blockedAnswer(ref, relPath, "filtered", {
      status: entry.status,
      added: null,
      removed: null,
      ...(typeof checked.sizeBytes === "number" ? { sizeBytes: checked.sizeBytes } : {}),
    });
  }

  const numstatArgs = parsed.unborn ? ["--cached", "--numstat", "-z", "--", relPath] : ["HEAD", "--numstat", "-z", "--", relPath];
  const numstatRes = entry.status === "untracked" || filtered
    ? null
    : await runner(repoRootReal, "diff", numstatArgs, { maxBytes: 16_384, timeoutMs: GIT_TIMEOUT_MS, disabledFilters });
  const stat = numstatRes?.ok ? parseNumstatZ(numstatRes.stdout).get(relPath) : undefined;

  if (sensitive) {
    let added = filtered ? null : (stat?.added ?? null);
    let removed = filtered ? null : (stat?.removed ?? null);
    if (!filtered && entry.status === "untracked" && checked.kind === "file" && (checked.sizeBytes ?? 0) <= GIT_MAX_FILE_BYTES) {
      const content = readRepoFile(repoRootReal, relPath);
      added = content ? countLinesInText(decodeUtf8(content.bytes)) : null;
      removed = content ? 0 : null;
    }
    return blockedAnswer(ref, relPath, "sensitive", { status: entry.status, added, removed });
  }

  if (checked.kind === "symlink") {
    return blockedAnswer(ref, relPath, "symlink", { status: entry.status, added: null, removed: null });
  }

  if (checked.kind === "file" && (checked.sizeBytes ?? 0) > GIT_MAX_FILE_BYTES) {
    return blockedAnswer(ref, relPath, "too-large", {
      status: entry.status,
      added: stat?.added ?? null,
      removed: stat?.removed ?? null,
      sizeBytes: checked.sizeBytes,
    });
  }

  if (entry.status === "untracked") {
    if (!isUntrackedTextPath(relPath)) {
      return blockedAnswer(ref, relPath, "untracked-type", { status: entry.status, added: null, removed: null, ...(typeof checked.sizeBytes === "number" ? { sizeBytes: checked.sizeBytes } : {}) });
    }
    const file = checked.kind === "file" ? readRepoFile(repoRootReal, relPath) : null;
    if (!file) return blockedAnswer(ref, relPath, "not-found", { status: entry.status });
    if (looksLikeBinaryBytes(file.bytes)) {
      return blockedAnswer(ref, relPath, "binary", {
        status: entry.status,
        added: null,
        removed: null,
        sizeBytes: checked.sizeBytes,
      });
    }
    const content = decodeUtf8(file.bytes).replace(/\r\n/g, "\n");
    const rawLines = content.length === 0 ? [] : content.endsWith("\n") ? content.slice(0, -1).split("\n") : content.split("\n");
    const diffLines: GitDiffLine[] = rawLines.map((line, idx) => ({ kind: "add", text: line, newLine: idx + 1 }));
    return {
      provider: ref.provider,
      sessionId: ref.sessionId,
      path: relPath,
      status: entry.status,
      added: diffLines.length,
      removed: 0,
      ...sliceDiffLines(diffLines, cursor, maxLines),
    };
  }

  if (stat?.binary) {
    return blockedAnswer(ref, relPath, "binary", {
      status: entry.status,
      added: null,
      removed: null,
      sizeBytes: checked.sizeBytes,
    });
  }

  const diffArgs = parsed.unborn
    ? ["--cached", "--unified=3", "--", relPath]
    : ["HEAD", "--unified=3", "--", relPath];
  const diffRes = await runner(repoRootReal, "diff", diffArgs, {
    maxBytes: GIT_MAX_DIFF_BYTES,
    timeoutMs: GIT_TIMEOUT_MS,
    disabledFilters,
  });
  if (!diffRes.ok) {
    throw gitError("GIT_FAILED", diffRes.timedOut ? "git diff timed out" : "could not read git diff");
  }
  const { lines: parsedLines, binary } = parseUnifiedDiff(diffRes.stdout);
  if (binary) {
    return blockedAnswer(ref, relPath, "binary", {
      status: entry.status,
      added: null,
      removed: null,
      sizeBytes: checked.sizeBytes,
    });
  }
  return {
    provider: ref.provider,
    sessionId: ref.sessionId,
    path: relPath,
    status: entry.status,
    added: stat?.added ?? null,
    removed: stat?.removed ?? null,
    ...sliceDiffLines(parsedLines, cursor, maxLines),
    ...(diffRes.truncated ? { truncated: true } : {}),
  };
}
