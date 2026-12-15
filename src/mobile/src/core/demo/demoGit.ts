import type { GitChangedFile, GitDiffLine, SessionGitDiff, SessionGitStatus } from "../sessionGit.ts";
import { demoError } from "./types.ts";

const PANEL_LINES: GitDiffLine[] = [
  { kind: "hunk", text: "@@ -16,9 +16,15 @@ export function clampPanelHeight" },
  { kind: "context", text: "export function clampPanelHeight(screenHeight: number, requested: number): number {", oldLine: 16, newLine: 16 },
  { kind: "del", text: "  return Math.min(screenHeight, requested);", oldLine: 17 },
  { kind: "add", text: "  const workAreaLimit = Math.max(240, Math.floor(screenHeight * 0.82)); // keep the bottom bar visible on portrait side monitors even when restored from landscape", newLine: 17 },
  { kind: "add", text: "  const normalized = Number.isFinite(requested) ? requested : 420;", newLine: 18 },
  { kind: "add", text: "  return Math.min(workAreaLimit, Math.max(180, normalized));", newLine: 19 },
  { kind: "context", text: "}", oldLine: 18, newLine: 20 },
  { kind: "hunk", text: "@@ -42,4 +48,8 @@ export function resolveMonitorHeight" },
  { kind: "context", text: "export function resolveMonitorHeight(activeWorkAreaHeight: number | null, fallbackHeight: number): number {", oldLine: 42, newLine: 48 },
  { kind: "del", text: "  return fallbackHeight;", oldLine: 43 },
  { kind: "add", text: "  if (typeof activeWorkAreaHeight === \"number\" && activeWorkAreaHeight >= 320) {", newLine: 49 },
  { kind: "add", text: "    return activeWorkAreaHeight;", newLine: 50 },
  { kind: "add", text: "  }", newLine: 51 },
  { kind: "add", text: "  return fallbackHeight;", newLine: 52 },
  { kind: "context", text: "}", oldLine: 44, newLine: 53 },
];

const SEARCH_LINES: GitDiffLine[] = [
  { kind: "hunk", text: "@@ -32,7 +32,11 @@ export function SearchBar" },
  { kind: "context", text: "  const onKeyDown = (event: KeyboardEvent) => {", oldLine: 32, newLine: 32 },
  { kind: "del", text: "    if (event.key === \"Escape\") onClear();", oldLine: 33 },
  { kind: "add", text: "    if (event.key === \"Escape\" && !event.isComposing) {", newLine: 33 },
  { kind: "add", text: "      if (query.trim().length > 0) onClear();", newLine: 34 },
  { kind: "add", text: "      else onClose();", newLine: 35 },
  { kind: "add", text: "    }", newLine: 36 },
  { kind: "context", text: "  };", oldLine: 34, newLine: 37 },
];

function longTestLines(): GitDiffLine[] {
  const out: GitDiffLine[] = [];
  for (let i = 1; i <= 245; i += 1) {
    out.push({
      kind: "add",
      newLine: i,
      text: `assert.equal(clampPanelHeight(${520 + (i % 7) * 120}, ${300 + i * 2}), expectedHeightForCase(${i}));`,
    });
  }
  return out;
}

const DEMO_FILES: GitChangedFile[] = [
  { path: "src/layout/panel.ts", status: "modified", unstaged: true, added: 7, removed: 2 },
  { path: "src/components/SearchBar.tsx", status: "modified", staged: true, added: 4, removed: 1 },
  { path: "src/layout/panel.test.ts", status: "untracked", added: 245, removed: 0 },
  { path: ".env.local", status: "modified", unstaged: true, added: 2, removed: 1, sensitive: true },
  { path: "assets/preview-sidebar.png", status: "untracked", added: null, removed: null, binary: true, sizeBytes: 42_600 },
  { path: "dist/bundle-report.json", status: "modified", unstaged: true, added: null, removed: null, tooLarge: true, sizeBytes: 786_432 },
];

export function demoGitStatus(params: Record<string, unknown>): SessionGitStatus {
  const provider = typeof params.provider === "string" ? params.provider : "claudeCode";
  const sessionId = typeof params.sessionId === "string" ? params.sessionId : "";
  if (sessionId === "demo-ask") {
    return { provider, sessionId, isGitRepo: true, branch: "main", files: [], totalFiles: 0, totalAdded: 0, totalRemoved: 0 };
  }
  if (sessionId !== "demo-need" && sessionId !== "demo-run") {
    return { provider, sessionId, isGitRepo: false, files: [], totalFiles: 0, totalAdded: 0, totalRemoved: 0 };
  }
  return {
    provider,
    sessionId,
    isGitRepo: true,
    branch: sessionId === "demo-run" ? "feat/search-shortcuts" : "fix/sidebar-height",
    files: DEMO_FILES.map((item) => ({ ...item })),
    totalFiles: DEMO_FILES.length,
    totalAdded: 258,
    totalRemoved: 4,
  };
}

export function demoGitDiff(params: Record<string, unknown>): SessionGitDiff {
  const provider = typeof params.provider === "string" ? params.provider : "claudeCode";
  const sessionId = typeof params.sessionId === "string" ? params.sessionId : "";
  const path = typeof params.path === "string" ? params.path : "";
  const cursor = typeof params.cursor === "number" && Number.isInteger(params.cursor) && params.cursor >= 0 ? params.cursor : 0;
  const maxLines = typeof params.maxLines === "number" && Number.isInteger(params.maxLines) ? Math.max(1, Math.min(400, params.maxLines)) : 200;

  if (sessionId !== "demo-need" && sessionId !== "demo-run") {
    return { provider, sessionId, path, blocked: "not-repo", lines: [], cursor: 0, nextCursor: null, hasMore: false, totalLines: 0 };
  }
  const entry = DEMO_FILES.find((item) => item.path === path);
  if (!entry) throw demoError("FORBIDDEN", "file is not modified in git");

  if (entry.sensitive) {
    return { provider, sessionId, path, status: entry.status, added: entry.added, removed: entry.removed, blocked: "sensitive", lines: [], cursor: 0, nextCursor: null, hasMore: false, totalLines: 0 };
  }
  if (entry.binary) {
    return { provider, sessionId, path, status: entry.status, added: null, removed: null, blocked: "binary", sizeBytes: entry.sizeBytes, lines: [], cursor: 0, nextCursor: null, hasMore: false, totalLines: 0 };
  }
  if (entry.tooLarge) {
    return { provider, sessionId, path, status: entry.status, added: null, removed: null, blocked: "too-large", sizeBytes: entry.sizeBytes, lines: [], cursor: 0, nextCursor: null, hasMore: false, totalLines: 0 };
  }

  const all = path === "src/layout/panel.ts" ? PANEL_LINES : path === "src/components/SearchBar.tsx" ? SEARCH_LINES : longTestLines();
  const safeCursor = Math.min(cursor, all.length);
  const lines = all.slice(safeCursor, safeCursor + maxLines);
  const next = safeCursor + lines.length;
  const hasMore = next < all.length;
  return {
    provider,
    sessionId,
    path,
    status: entry.status,
    added: entry.added,
    removed: entry.removed,
    lines,
    cursor: safeCursor,
    nextCursor: hasMore ? next : null,
    hasMore,
    totalLines: all.length,
  };
}
