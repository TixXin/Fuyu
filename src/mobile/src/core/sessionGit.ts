export type GitFileStatus = "modified" | "added" | "deleted" | "renamed" | "copied" | "untracked" | "unmerged";
export type GitDiffReason = "sensitive" | "binary" | "too-large" | "filtered" | "untracked-type" | "symlink" | "not-changed" | "not-repo" | "not-found";

export interface GitChangedFile {
  path: string;
  oldPath?: string;
  status: GitFileStatus;
  staged?: boolean;
  unstaged?: boolean;
  added: number | null;
  removed: number | null;
  binary?: boolean;
  sensitive?: boolean;
  tooLarge?: boolean;
  sizeBytes?: number;
}

export interface SessionGitStatus {
  provider: string;
  sessionId: string;
  isGitRepo: boolean;
  branch?: string;
  detached?: boolean;
  files: GitChangedFile[];
  totalFiles: number;
  truncated?: boolean;
  totalAdded: number;
  totalRemoved: number;
}

export interface GitDiffLine {
  kind: "add" | "del" | "context" | "hunk" | "meta";
  text: string;
  oldLine?: number;
  newLine?: number;
}

export interface SessionGitDiff {
  provider: string;
  sessionId: string;
  path: string;
  status?: GitFileStatus;
  added?: number | null;
  removed?: number | null;
  blocked?: GitDiffReason;
  lines: GitDiffLine[];
  cursor: number;
  nextCursor: number | null;
  hasMore: boolean;
  totalLines: number;
  truncated?: boolean;
  sizeBytes?: number;
}

export const GIT_DIFF_PAGE_LINES = 200;

const VALID_STATUSES = new Set<GitFileStatus>(["modified", "added", "deleted", "renamed", "copied", "untracked", "unmerged"]);
const VALID_REASONS = new Set<GitDiffReason>(["sensitive", "binary", "too-large", "filtered", "untracked-type", "symlink", "not-changed", "not-repo", "not-found"]);
const VALID_LINE_KINDS = new Set<GitDiffLine["kind"]>(["add", "del", "context", "hunk", "meta"]);
const UNSAFE_LABEL_CHARS = new RegExp("[\\x00-\\x1f\\x7f-\\x9f\\u200b-\\u200f\\u202a-\\u202e\\u2066-\\u2069\\ufeff]", "g");

function isRecord(value: unknown): value is Record<string, unknown> {
  return typeof value === "object" && value !== null && !Array.isArray(value);
}

function cleanLabel(raw: unknown, maxLen = 512): string {
  if (typeof raw !== "string") return "";
  const cleaned = raw.replace(UNSAFE_LABEL_CHARS, "").trim();
  return cleaned.length > maxLen ? cleaned.slice(0, maxLen) : cleaned;
}

function nonNegativeInt(raw: unknown): number | null {
  return typeof raw === "number" && Number.isInteger(raw) && raw >= 0 ? raw : null;
}

export function supportsGitChanges(about: { methods?: string[] } | null | undefined): boolean {
  const methods = about?.methods;
  return Array.isArray(methods) && methods.includes("git.status") && methods.includes("git.diff");
}

export function shouldShowChangesEntry(
  about: { methods?: string[] } | null | undefined,
  status: SessionGitStatus | null | undefined,
): boolean {
  return supportsGitChanges(about) && Boolean(status?.isGitRepo && status.totalFiles > 0);
}

export function normalizeGitFile(raw: unknown): GitChangedFile | null {
  if (!isRecord(raw)) return null;
  const path = cleanLabel(raw.path, 512);
  if (!path) return null;
  const status = typeof raw.status === "string" && VALID_STATUSES.has(raw.status as GitFileStatus)
    ? (raw.status as GitFileStatus)
    : "modified";
  const oldPath = cleanLabel(raw.oldPath, 512);
  const added = nonNegativeInt(raw.added);
  const removed = nonNegativeInt(raw.removed);
  const sizeBytes = nonNegativeInt(raw.sizeBytes);
  return {
    path,
    ...(oldPath ? { oldPath } : {}),
    status,
    ...(raw.staged === true ? { staged: true } : {}),
    ...(raw.unstaged === true ? { unstaged: true } : {}),
    added,
    removed,
    ...(raw.binary === true ? { binary: true } : {}),
    ...(raw.sensitive === true ? { sensitive: true } : {}),
    ...(raw.tooLarge === true ? { tooLarge: true } : {}),
    ...(sizeBytes !== null ? { sizeBytes } : {}),
  };
}

export function normalizeGitStatus(raw: unknown): SessionGitStatus | null {
  if (!isRecord(raw)) return null;
  const provider = cleanLabel(raw.provider, 64);
  const sessionId = cleanLabel(raw.sessionId, 200);
  const isGitRepo = raw.isGitRepo === true;
  const branch = cleanLabel(raw.branch, 160);
  const rawFiles = Array.isArray(raw.files) ? raw.files : [];
  const files: GitChangedFile[] = [];
  for (const item of rawFiles) {
    const entry = normalizeGitFile(item);
    if (entry) files.push(entry);
  }
  const totalFiles = nonNegativeInt(raw.totalFiles) ?? files.length;
  const totalAdded = nonNegativeInt(raw.totalAdded) ?? files.reduce((sum, item) => sum + (item.added ?? 0), 0);
  const totalRemoved = nonNegativeInt(raw.totalRemoved) ?? files.reduce((sum, item) => sum + (item.removed ?? 0), 0);
  return {
    provider,
    sessionId,
    isGitRepo,
    ...(branch ? { branch } : {}),
    ...(raw.detached === true ? { detached: true } : {}),
    files,
    totalFiles,
    ...(raw.truncated === true ? { truncated: true } : {}),
    totalAdded,
    totalRemoved,
  };
}

export function normalizeGitDiff(raw: unknown): SessionGitDiff | null {
  if (!isRecord(raw)) return null;
  const provider = cleanLabel(raw.provider, 64);
  const sessionId = cleanLabel(raw.sessionId, 200);
  const path = cleanLabel(raw.path, 512);
  if (!path) return null;
  const status = typeof raw.status === "string" && VALID_STATUSES.has(raw.status as GitFileStatus)
    ? (raw.status as GitFileStatus)
    : undefined;
  const blocked = typeof raw.blocked === "string" && VALID_REASONS.has(raw.blocked as GitDiffReason)
    ? (raw.blocked as GitDiffReason)
    : undefined;
  const rawLines = Array.isArray(raw.lines) ? raw.lines : [];
  const lines: GitDiffLine[] = [];
  for (const item of rawLines) {
    if (!isRecord(item)) continue;
    if (typeof item.kind !== "string" || !VALID_LINE_KINDS.has(item.kind as GitDiffLine["kind"])) continue;
    if (typeof item.text !== "string") continue;
    const oldLine = nonNegativeInt(item.oldLine);
    const newLine = nonNegativeInt(item.newLine);
    lines.push({
      kind: item.kind as GitDiffLine["kind"],
      text: item.text,
      ...(oldLine !== null ? { oldLine } : {}),
      ...(newLine !== null ? { newLine } : {}),
    });
  }
  const cursor = nonNegativeInt(raw.cursor) ?? 0;
  const nextCursor = nonNegativeInt(raw.nextCursor);
  const totalLines = nonNegativeInt(raw.totalLines) ?? cursor + lines.length;
  const hasMore = raw.hasMore === true && nextCursor !== null && nextCursor > cursor;
  const added = raw.added === null ? null : nonNegativeInt(raw.added) ?? undefined;
  const removed = raw.removed === null ? null : nonNegativeInt(raw.removed) ?? undefined;
  const sizeBytes = nonNegativeInt(raw.sizeBytes) ?? undefined;
  return {
    provider,
    sessionId,
    path,
    ...(status ? { status } : {}),
    ...(added !== undefined ? { added } : {}),
    ...(removed !== undefined ? { removed } : {}),
    ...(blocked ? { blocked } : {}),
    lines,
    cursor,
    nextCursor: hasMore ? nextCursor : null,
    hasMore,
    totalLines,
    ...(raw.truncated === true ? { truncated: true } : {}),
    ...(sizeBytes !== undefined ? { sizeBytes } : {}),
  };
}

export function mergeGitDiffPage(prev: SessionGitDiff | null, next: SessionGitDiff): SessionGitDiff {
  if (!prev || next.cursor === 0 || next.blocked || prev.path !== next.path) {
    return next;
  }
  if (next.cursor < prev.lines.length) {
    const kept = prev.lines.slice(0, next.cursor);
    return {
      ...next,
      lines: [...kept, ...next.lines],
      cursor: 0,
    };
  }
  return {
    ...next,
    lines: [...prev.lines, ...next.lines],
    cursor: 0,
  };
}

export function splitFilePath(path: string): { name: string; dir: string } {
  const normalized = path.replace(/\\/g, "/");
  const idx = normalized.lastIndexOf("/");
  if (idx < 0) return { name: normalized, dir: "" };
  return { name: normalized.slice(idx + 1), dir: normalized.slice(0, idx) };
}

export function diffLinePrefix(kind: GitDiffLine["kind"]): string {
  if (kind === "add") return "+";
  if (kind === "del") return "-";
  if (kind === "context") return " ";
  return "";
}

export function formatBytesLabel(bytes: number | undefined): string | null {
  if (typeof bytes !== "number" || !Number.isFinite(bytes) || bytes < 0) return null;
  if (bytes < 1024) return `${bytes} B`;
  const kb = bytes / 1024;
  if (kb < 1024) return `${Math.round(kb)} KB`;
  const mb = kb / 1024;
  return `${mb >= 10 ? Math.round(mb) : mb.toFixed(1)} MB`;
}

export function statusLabelKey(status: GitFileStatus) {
  switch (status) {
    case "added":
      return "changesStatusAdded" as const;
    case "deleted":
      return "changesStatusDeleted" as const;
    case "renamed":
      return "changesStatusRenamed" as const;
    case "copied":
      return "changesStatusCopied" as const;
    case "untracked":
      return "changesStatusUntracked" as const;
    case "unmerged":
      return "changesStatusUnmerged" as const;
    default:
      return "changesStatusModified" as const;
  }
}

export type BlockedDiffCopy = {
  icon: "lock" | "file" | "info";
  titleKey:
    | "changesDiffSensitiveTitle"
    | "changesDiffBinaryTitle"
    | "changesDiffTooLargeTitle"
    | "changesDiffFilteredTitle"
    | "changesDiffUntrackedTypeTitle"
    | "changesDiffSymlinkTitle"
    | "changesDiffNotChangedTitle"
    | "changesNotRepoTitle"
    | "changesDiffEmptyTitle";
  bodyKey:
    | "changesDiffSensitiveBody"
    | "changesDiffBinaryBody"
    | "changesDiffTooLargeBody"
    | "changesDiffFilteredBody"
    | "changesDiffUntrackedTypeBody"
    | "changesDiffSymlinkBody"
    | "changesDiffNotChangedBody"
    | "changesNotRepoBody"
    | "changesDiffEmptyBody";
};

export function blockedDiffCopyKeys(reason: GitDiffReason): BlockedDiffCopy {
  switch (reason) {
    case "sensitive":
      return { icon: "lock", titleKey: "changesDiffSensitiveTitle", bodyKey: "changesDiffSensitiveBody" };
    case "binary":
      return { icon: "file", titleKey: "changesDiffBinaryTitle", bodyKey: "changesDiffBinaryBody" };
    case "too-large":
      return { icon: "file", titleKey: "changesDiffTooLargeTitle", bodyKey: "changesDiffTooLargeBody" };
    case "filtered":
      return { icon: "lock", titleKey: "changesDiffFilteredTitle", bodyKey: "changesDiffFilteredBody" };
    case "untracked-type":
      return { icon: "file", titleKey: "changesDiffUntrackedTypeTitle", bodyKey: "changesDiffUntrackedTypeBody" };
    case "symlink":
      return { icon: "lock", titleKey: "changesDiffSymlinkTitle", bodyKey: "changesDiffSymlinkBody" };
    case "not-changed":
      return { icon: "info", titleKey: "changesDiffNotChangedTitle", bodyKey: "changesDiffNotChangedBody" };
    case "not-repo":
      return { icon: "info", titleKey: "changesNotRepoTitle", bodyKey: "changesNotRepoBody" };
    case "not-found":
      return { icon: "file", titleKey: "changesDiffEmptyTitle", bodyKey: "changesDiffEmptyBody" };
  }
}
