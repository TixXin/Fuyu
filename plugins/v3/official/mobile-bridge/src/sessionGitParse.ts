import {
  GIT_BINARY_PROBE_BYTES,
  GIT_DIFF_MAX_LINES,
  GIT_MAX_FILTER_NAMES,
  validateGitFilterName,
  type GitDiffLine,
  type GitFileStatus,
} from "./sessionGitRules.ts";

export interface PorcelainEntry {
  path: string;
  oldPath?: string;
  status: GitFileStatus;
  staged: boolean;
  unstaged: boolean;
}

export interface PorcelainResult {
  branch?: string;
  detached: boolean;
  unborn: boolean;
  entries: PorcelainEntry[];
}

export interface NumstatEntry {
  added: number | null;
  removed: number | null;
  binary: boolean;
}

function classifyPorcelain(x: string, y: string): GitFileStatus {
  if (x === "?" && y === "?") return "untracked";
  if (x === "U" || y === "U" || (x === "A" && y === "A") || (x === "D" && y === "D")) return "unmerged";
  if (x === "R" || y === "R") return "renamed";
  if (x === "C" || y === "C") return "copied";
  if (x === "A") return "added";
  if (x === "D" || y === "D") return "deleted";
  return "modified";
}

function parseBranchHeader(header: string): { branch?: string; detached: boolean; unborn: boolean } {
  const text = header.slice(3).trim();
  if (!text) return { detached: false, unborn: false };
  const unbornMatch = /^(?:No commits yet on|Initial commit on)\s+(.+)$/.exec(text);
  if (unbornMatch) {
    return { branch: unbornMatch[1].trim(), detached: false, unborn: true };
  }
  if (text.startsWith("HEAD (no branch)")) {
    return { branch: "HEAD", detached: true, unborn: false };
  }
  const dots = text.indexOf("...");
  const branch = (dots >= 0 ? text.slice(0, dots) : text.split(/\s+/)[0] ?? "").trim();
  return { branch: branch || undefined, detached: branch === "HEAD", unborn: false };
}

export function parsePorcelainZ(stdout: string, options: { truncated?: boolean } = {}): PorcelainResult {
  const tokens = stdout.split("\u0000");
  let branch: string | undefined;
  let detached = false;
  let unborn = false;
  const entries: PorcelainEntry[] = [];
  for (let i = 0; i < tokens.length; i += 1) {
    const token = tokens[i];
    if (!token) continue;
    if (token.startsWith("## ")) {
      const parsed = parseBranchHeader(token);
      branch = parsed.branch;
      detached = parsed.detached;
      unborn = parsed.unborn;
      continue;
    }
    if (token.length < 4 || token[2] !== " ") continue;
    const x = token[0];
    const y = token[1];
    if (x === "!" && y === "!") continue;
    const path = token.slice(3);
    let oldPath: string | undefined;
    if (x === "R" || x === "C" || y === "R" || y === "C") {
      oldPath = tokens[i + 1] || undefined;
      i += 1;
    }
    if (!path || path.endsWith("/")) continue;
    entries.push({
      path,
      ...(oldPath ? { oldPath } : {}),
      status: classifyPorcelain(x, y),
      staged: x !== " " && x !== "?",
      unstaged: y !== " " && y !== "?",
    });
  }
  if (options.truncated) entries.pop();
  return { branch, detached, unborn, entries };
}

export function parseNumstatZ(stdout: string): Map<string, NumstatEntry> {
  const map = new Map<string, NumstatEntry>();
  const tokens = stdout.split("\u0000");
  for (let i = 0; i < tokens.length; i += 1) {
    const token = tokens[i];
    if (!token) continue;
    const tab1 = token.indexOf("\t");
    if (tab1 < 0) continue;
    const tab2 = token.indexOf("\t", tab1 + 1);
    if (tab2 < 0) continue;
    const addedRaw = token.slice(0, tab1);
    const removedRaw = token.slice(tab1 + 1, tab2);
    let filePath = token.slice(tab2 + 1);
    if (filePath === "") {
      const nextNew = tokens[i + 2];
      if (nextNew) filePath = nextNew;
      i += 2;
    }
    if (!filePath) continue;
    const binary = addedRaw === "-" || removedRaw === "-";
    const added = binary ? null : Number.parseInt(addedRaw, 10);
    const removed = binary ? null : Number.parseInt(removedRaw, 10);
    map.set(filePath, {
      added: Number.isFinite(added) ? added : null,
      removed: Number.isFinite(removed) ? removed : null,
      binary,
    });
  }
  return map;
}

const HUNK_HEADER = /^@@\s+-(\d+)(?:,\d+)?\s+\+(\d+)(?:,\d+)?\s+@@(.*)$/;

export function parseUnifiedDiff(stdout: string): { lines: GitDiffLine[]; binary: boolean } {
  const rawLines = stdout.replace(/\r\n/g, "\n").split("\n");
  if (rawLines.length > 0 && rawLines[rawLines.length - 1] === "") rawLines.pop();
  const lines: GitDiffLine[] = [];
  let binary = false;
  let inHunk = false;
  let oldNum = 0;
  let newNum = 0;

  for (const raw of rawLines) {
    if (!inHunk) {
      if (raw.startsWith("Binary files ") || raw === "GIT binary patch") {
        binary = true;
        continue;
      }
      const match = HUNK_HEADER.exec(raw);
      if (match) {
        inHunk = true;
        oldNum = Number.parseInt(match[1], 10);
        newNum = Number.parseInt(match[2], 10);
        lines.push({ kind: "hunk", text: raw });
      }
      continue;
    }
    const nextHunk = HUNK_HEADER.exec(raw);
    if (nextHunk) {
      oldNum = Number.parseInt(nextHunk[1], 10);
      newNum = Number.parseInt(nextHunk[2], 10);
      lines.push({ kind: "hunk", text: raw });
      continue;
    }
    if (raw.startsWith("diff --git ")) {
      inHunk = false;
      continue;
    }
    if (raw.startsWith("+")) {
      lines.push({ kind: "add", text: raw.slice(1), newLine: newNum });
      newNum += 1;
    } else if (raw.startsWith("-")) {
      lines.push({ kind: "del", text: raw.slice(1), oldLine: oldNum });
      oldNum += 1;
    } else if (raw.startsWith(" ")) {
      lines.push({ kind: "context", text: raw.slice(1), oldLine: oldNum, newLine: newNum });
      oldNum += 1;
      newNum += 1;
    } else if (raw.startsWith("\\")) {
      lines.push({ kind: "meta", text: raw });
    }
  }
  return { lines, binary };
}

export function sliceDiffLines(
  all: readonly GitDiffLine[],
  cursor: number,
  maxLines: number,
): { lines: GitDiffLine[]; cursor: number; nextCursor: number | null; hasMore: boolean; totalLines: number } {
  const safeCursor = Math.max(0, Math.min(cursor, all.length));
  const safeMax = Math.max(1, Math.min(maxLines, GIT_DIFF_MAX_LINES));
  const lines = all.slice(safeCursor, safeCursor + safeMax);
  const next = safeCursor + lines.length;
  const hasMore = next < all.length;
  return {
    lines,
    cursor: safeCursor,
    nextCursor: hasMore ? next : null,
    hasMore,
    totalLines: all.length,
  };
}

export function looksLikeBinaryBytes(bytes: Uint8Array): boolean {
  const len = Math.min(bytes.byteLength, GIT_BINARY_PROBE_BYTES);
  for (let i = 0; i < len; i += 1) {
    if (bytes[i] === 0) return true;
  }
  return false;
}

export function countLinesInText(content: string): number {
  if (!content) return 0;
  const normalized = content.replace(/\r\n/g, "\n");
  const lines = normalized.split("\n");
  return normalized.endsWith("\n") ? lines.length - 1 : lines.length;
}

export function parseFilterConfigNamesZ(stdout: string): { ok: true; names: string[] } | { ok: false } {
  const names = new Set<string>();
  const tokens = stdout.split("\u0000");
  for (const token of tokens) {
    if (!token) continue;
    const firstDot = token.indexOf(".");
    const lastDot = token.lastIndexOf(".");
    if (firstDot <= 0 || lastDot <= firstDot) continue;
    if (token.slice(0, firstDot).toLowerCase() !== "filter") continue;
    const name = token.slice(firstDot + 1, lastDot);
    try {
      validateGitFilterName(name);
    } catch {
      return { ok: false };
    }
    names.add(name);
    if (names.size > GIT_MAX_FILTER_NAMES) return { ok: false };
  }
  return { ok: true, names: Array.from(names).sort() };
}

export function parseCheckAttrFilterZ(stdout: string): Set<string> {
  const filtered = new Set<string>();
  const tokens = stdout.split("\u0000");
  for (let i = 0; i + 2 < tokens.length; i += 3) {
    const filePath = tokens[i];
    const attr = tokens[i + 1];
    const value = tokens[i + 2];
    if (!filePath || attr !== "filter") continue;
    if (value && value !== "unspecified" && value !== "unset") {
      filtered.add(filePath);
    }
  }
  return filtered;
}
