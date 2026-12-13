import { execFileSync } from "node:child_process";
import path from "node:path";
import { fileURLToPath } from "node:url";

export const USER_FACING_PREFIXES = ["src/desktop/ui/", "src/desktop/tauri/src/", "plugins/v3/official/"];
const CRATE_SOURCE = /^src\/desktop\/tauri\/crates\/[^/]+\/src\//;
const INTERNAL_SCOPES = new Set(["tooling", "release", "tasks", "docs", "ci", "tests", "test", "dev", "mq", "scripts", "island-lab"]);
const SUBJECT_RE = /^(feat|fix|perf)(?:\(([^)]+)\))?!?:\s*/;
const NOTE_LINE = /^Release note( \(en\))?:\s*(.+)$/;
const EMPTY_PLACEHOLDER = /^(?:-|todo|tbd|none|n\/a|\.+)$/i;
const COMMIT_MARK = "<<<FUYU_COMMIT>>>";
const FILES_MARK = "<<<FUYU_FILES>>>";
const FIELD_SEP = "\x1f";

export function isTestOnlySourceFile(file) {
  const norm = String(file ?? "").replace(/\\/g, "/").trim();
  if (!norm) return true;
  if (/(^|\/)(__tests__|tests|test)\//i.test(norm)) return true;
  if (/(^|\/)(tests?\.rs|[^/]+_tests\.rs|[^/]+\.(test|spec)\.[^/]+)$/i.test(norm)) return true;
  return false;
}

export function isUserFacingFile(file) {
  const norm = String(file ?? "").replace(/\\/g, "/").trim();
  return (USER_FACING_PREFIXES.some((prefix) => norm.startsWith(prefix)) || CRATE_SOURCE.test(norm)) && !isTestOnlySourceFile(norm);
}

export function needsReleaseNote(commit) {
  const subject = String(commit?.subject ?? "").trim();
  const match = SUBJECT_RE.exec(subject);
  if (!match) return false;
  const scope = (match[2] ?? "").trim().toLowerCase();
  if (scope && INTERNAL_SCOPES.has(scope)) return false;
  return Array.isArray(commit?.files) && commit.files.some(isUserFacingFile);
}

export function inspectReleaseNotes(body = "") {
  let hasZh = false;
  let hasEn = false;
  for (const raw of String(body ?? "").replace(/\r\n/g, "\n").split("\n")) {
    const match = NOTE_LINE.exec(raw.trim());
    if (!match) continue;
    const text = match[2].trim();
    if (!text || EMPTY_PLACEHOLDER.test(text)) continue;
    if (match[1]) hasEn = true;
    else hasZh = true;
  }
  const missing = [];
  if (!hasZh) missing.push("Release note:");
  if (!hasEn) missing.push("Release note (en):");
  return { hasZh, hasEn, missing };
}

export function findMissingReleaseNotes(commits) {
  const out = [];
  for (const commit of commits) {
    if (!needsReleaseNote(commit)) continue;
    const check = inspectReleaseNotes(commit.body);
    if (check.missing.length === 0) continue;
    out.push({
      hash: commit.hash ?? "",
      subject: commit.subject ?? "",
      missing: check.missing,
      files: (commit.files ?? []).filter(isUserFacingFile),
    });
  }
  return out;
}

export function formatMissingReleaseNotes(missing, prefix = "[land-check]") {
  if (!Array.isArray(missing) || missing.length === 0) return [];
  const lines = [
    `${prefix} 提示：以下 ${missing.length} 个用户可见提交缺少 Release note（会影响每小时 beta 计数与更新说明，格式见 docs/releases/README.md）：`,
  ];
  for (const item of missing) {
    lines.push(`  - ${item.hash} ${item.subject}  [缺 ${item.missing.join("、")}]`);
  }
  lines.push(`${prefix} 补写建议：若 HEAD 是你刚做的提交，用 git commit --amend 在正文末尾加上：`);
  lines.push("    Release note: <中文一句：写用户可感知的变化或修复现象>");
  lines.push("    Release note (en): <One English sentence matching the Chinese note>");
  lines.push(`${prefix} 已有后续提交或属于他人提交时无需重写历史，发版草稿（pnpm release:version）会列出供补全。`);
  return lines;
}

export function parseGitLog(raw) {
  const commits = [];
  for (const chunk of String(raw ?? "").split(COMMIT_MARK)) {
    const trimmed = chunk.trim();
    if (!trimmed) continue;
    const markerAt = trimmed.indexOf(FILES_MARK);
    const metaPart = markerAt === -1 ? trimmed : trimmed.slice(0, markerAt);
    const filesPart = markerAt === -1 ? "" : trimmed.slice(markerAt + FILES_MARK.length);
    const firstSep = metaPart.indexOf(FIELD_SEP);
    if (firstSep === -1) continue;
    const secondSep = metaPart.indexOf(FIELD_SEP, firstSep + 1);
    if (secondSep === -1) continue;
    const hash = metaPart.slice(0, firstSep).trim();
    const subject = metaPart.slice(firstSep + 1, secondSep).trim();
    const body = metaPart.slice(secondSep + 1);
    const files = filesPart
      .replace(/\r\n/g, "\n")
      .split("\n")
      .map((line) => line.trim())
      .filter(Boolean);
    commits.push({ hash, subject, body, files });
  }
  return commits;
}

export function collectCommitsFromGit(range = "origin/main..HEAD", extraArgs = [], cwd = process.cwd()) {
  try {
    const format = `${COMMIT_MARK}%h%x1f%s%x1f%B${FILES_MARK}`;
    const raw = execFileSync("git", ["log", range, "--no-merges", "--name-only", `--format=${format}`, ...extraArgs], {
      cwd,
      encoding: "utf8",
      maxBuffer: 32 * 1024 * 1024,
    });
    return parseGitLog(raw);
  } catch {
    return [];
  }
}

export function checkLandingReleaseNotes(range = "origin/main..HEAD", options = {}) {
  const commits = collectCommitsFromGit(range, options.extraArgs ?? [], options.cwd ?? process.cwd());
  const missing = findMissingReleaseNotes(commits);
  return {
    commits,
    missing,
    lines: formatMissingReleaseNotes(missing, options.prefix ?? "[land-check]"),
  };
}

function main(args = []) {
  let range = "origin/main..HEAD";
  const extraArgs = [];
  for (let i = 0; i < args.length; i += 1) {
    const arg = args[i];
    if (arg === "--since" && args[i + 1]) {
      extraArgs.push(`--since=${args[i + 1]}`);
      i += 1;
    } else if (arg.startsWith("--since=")) {
      extraArgs.push(arg);
    } else if (!arg.startsWith("-")) {
      range = arg;
    }
  }
  const { missing, lines } = checkLandingReleaseNotes(range, { extraArgs, prefix: "[release-notes]" });
  if (missing.length === 0) {
    console.log(`[release-notes] ${range}: 所有用户可见的 feat/fix/perf 提交均已包含中英文 Release note。`);
    return 0;
  }
  for (const line of lines) console.log(line);
  return 0;
}

if (process.argv[1] && path.resolve(process.argv[1]) === fileURLToPath(import.meta.url)) {
  process.exit(main(process.argv.slice(2)));
}
