export const GIT_MODES = ["normal", "clean", "nonrepo", "many"];
export const GIT_METHODS = ["git.status", "git.diff"];

export function applyFakeGitCommand(state, mode = "on") {
  if (mode === "off") {
    state.gitEnabled = false;
    return { ok: true, message: "仓库改动查看已关闭（默认与真电脑端一致；重连或重进会话生效）" };
  }
  if (mode === "on") {
    state.gitEnabled = true;
    return { ok: true, message: `仓库改动查看已开启（模式 ${state.gitMode}；重连或重进会话生效）` };
  }
  if (!GIT_MODES.includes(mode)) {
    return { ok: false, message: `没有这种改动模式：${mode}（off | on | ${GIT_MODES.join(" | ")}）` };
  }
  state.gitEnabled = true;
  state.gitMode = mode;
  return { ok: true, message: `仓库改动查看已开启，模式 ${mode}` };
}

const fail = (code, message) => Object.assign(new Error(message ?? code), { code });

const RESIZE_LINES = [
  { kind: "hunk", text: "@@ -10,8 +10,12 @@ fn resize(window: &Window)" },
  { kind: "context", text: "pub fn resize(window: &Window) -> Result<f64, Error> {", oldLine: 10, newLine: 10 },
  { kind: "del", text: "    let origin = window.primary_monitor()?.position();", oldLine: 11 },
  { kind: "add", text: "    let monitor = window.current_monitor()?.ok_or(Error::NoMonitor)?;", newLine: 11 },
  { kind: "add", text: "    let scale = monitor.scale_factor();", newLine: 12 },
  { kind: "add", text: "    let origin = monitor.position().to_logical::<f64>(scale); // 这一行故意写得很长用来核对手机端等宽代码区的横向滚动是否顺畅，不折行也不截断末尾内容", newLine: 13 },
  { kind: "context", text: "    apply_origin(window, origin);", oldLine: 12, newLine: 14 },
  { kind: "del", text: "    Ok(1.0)", oldLine: 13 },
  { kind: "add", text: "    Ok(scale)", newLine: 15 },
  { kind: "context", text: "}", oldLine: 14, newLine: 16 },
];

const OLD_HELPER_LINES = [
  { kind: "hunk", text: "@@ -1,6 +0,0 @@" },
  { kind: "del", text: "pub fn legacy_primary_scale() -> f64 {", oldLine: 1 },
  { kind: "del", text: "    1.0", oldLine: 2 },
  { kind: "del", text: "}", oldLine: 3 },
];

function longTestsLines() {
  return Array.from({ length: 260 }, (_, idx) => ({
    kind: "add",
    newLine: idx + 1,
    text: `#[test] fn multi_monitor_case_${String(idx + 1).padStart(3, "0")}() { assert_eq!(scale_for_case(${idx + 1}), ${((idx % 3) + 1).toFixed(1)}); }`,
  }));
}

const BASE_FILES = [
  { path: "src/window/resize.rs", status: "modified", unstaged: true, added: 4, removed: 2 },
  { path: "src/window/tests.rs", status: "untracked", added: 260, removed: 0 },
  { path: ".env.local", status: "modified", unstaged: true, added: 3, removed: 1, sensitive: true },
  { path: "assets/tray-icon.png", status: "modified", staged: true, added: null, removed: null, binary: true, sizeBytes: 18_420 },
  { path: "logs/trace-dump.json", status: "modified", unstaged: true, added: null, removed: null, tooLarge: true, sizeBytes: 840_000 },
  { path: "src/window/old_helper.rs", status: "deleted", unstaged: true, added: 0, removed: 3 },
];

function manyFiles() {
  const extra = Array.from({ length: 199 }, (_, i) => ({
    path: `src/generated/case_${String(i + 1).padStart(3, "0")}.ts`,
    status: "modified",
    unstaged: true,
    added: 2,
    removed: 1,
  }));
  return [...BASE_FILES, ...extra].slice(0, 200);
}

export function fakeGitStatus(mode, params) {
  const provider = typeof params.provider === "string" ? params.provider : "claudeCode";
  const sessionId = typeof params.sessionId === "string" ? params.sessionId : "";
  if (mode === "nonrepo") {
    return { provider, sessionId, isGitRepo: false, files: [], totalFiles: 0, totalAdded: 0, totalRemoved: 0 };
  }
  if (mode === "clean") {
    return { provider, sessionId, isGitRepo: true, branch: "main", files: [], totalFiles: 0, totalAdded: 0, totalRemoved: 0 };
  }
  if (mode === "many") {
    const files = manyFiles();
    return {
      provider,
      sessionId,
      isGitRepo: true,
      branch: "feat/bulk-refactor",
      files,
      totalFiles: 205,
      truncated: true,
      totalAdded: 665,
      totalRemoved: 205,
    };
  }
  if (sessionId === "s-done" || sessionId === "s-idle") {
    return { provider, sessionId, isGitRepo: false, files: [], totalFiles: 0, totalAdded: 0, totalRemoved: 0 };
  }
  if (sessionId === "s-ask") {
    return { provider, sessionId, isGitRepo: true, branch: "main", files: [], totalFiles: 0, totalAdded: 0, totalRemoved: 0 };
  }
  return {
    provider,
    sessionId,
    isGitRepo: true,
    branch: sessionId === "s-run" ? "feat/settings-groups" : "feat/mobile-diff-view",
    files: BASE_FILES.map((item) => ({ ...item })),
    totalFiles: BASE_FILES.length,
    totalAdded: 267,
    totalRemoved: 6,
  };
}

export function fakeGitDiff(mode, params) {
  const provider = typeof params.provider === "string" ? params.provider : "claudeCode";
  const sessionId = typeof params.sessionId === "string" ? params.sessionId : "";
  const path = typeof params.path === "string" ? params.path : "";
  const cursor = Number.isInteger(params.cursor) && params.cursor >= 0 ? params.cursor : 0;
  const maxLines = Number.isInteger(params.maxLines) ? Math.max(1, Math.min(400, params.maxLines)) : 200;

  if (!path || path.includes("..") || path.startsWith("/") || path.includes("\\") || path.includes("\0")) {
    throw fail("BAD_PARAMS", "invalid relative path");
  }
  const status = fakeGitStatus(mode, { provider, sessionId });
  if (!status.isGitRepo) {
    return { provider, sessionId, path, blocked: "not-repo", lines: [], cursor: 0, nextCursor: null, hasMore: false, totalLines: 0 };
  }
  const entry = status.files.find((item) => item.path === path);
  if (!entry) throw fail("FORBIDDEN", "file is not modified in git");

  if (entry.sensitive) {
    return { provider, sessionId, path, status: entry.status, added: entry.added, removed: entry.removed, blocked: "sensitive", lines: [], cursor: 0, nextCursor: null, hasMore: false, totalLines: 0 };
  }
  if (entry.binary) {
    return { provider, sessionId, path, status: entry.status, added: null, removed: null, blocked: "binary", sizeBytes: entry.sizeBytes, lines: [], cursor: 0, nextCursor: null, hasMore: false, totalLines: 0 };
  }
  if (entry.tooLarge) {
    return { provider, sessionId, path, status: entry.status, added: null, removed: null, blocked: "too-large", sizeBytes: entry.sizeBytes, lines: [], cursor: 0, nextCursor: null, hasMore: false, totalLines: 0 };
  }

  const all = path === "src/window/resize.rs"
    ? RESIZE_LINES
    : path === "src/window/old_helper.rs"
      ? OLD_HELPER_LINES
      : path === "src/window/tests.rs"
        ? longTestsLines()
        : [
            { kind: "hunk", text: "@@ -1,3 +1,4 @@" },
            { kind: "del", text: "export const value = 1;", oldLine: 1 },
            { kind: "add", text: "export const value = 2;", newLine: 1 },
            { kind: "add", text: "export const updated = true;", newLine: 2 },
          ];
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
