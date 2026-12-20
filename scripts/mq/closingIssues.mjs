import { INTEGRATION_BRANCH, tryGit } from "./settings.mjs";

const ARCHIVE_TASK_FILE = /^docs\/tasks\/0-archive\/[A-Z]\/[^/]+\.md$/;
const ACTIVE_TASK_FILE = /^docs\/tasks\/[A-Z]\/[^/]+\.md$/;
const DONE_STATUSES = new Set(["完成", "已完成"]);
const FALSEY_KEEP_OPEN = new Set(["false", "0", "no"]);
const WAIT_STATUS = /等(?:真机)?验[证收]|待用户确认/;

export function parseTaskFrontmatter(text) {
  if (typeof text !== "string") return {};
  const normalized = text.replace(/\r\n/g, "\n");
  const match = /^---\n([\s\S]*?)\n---(?:\n|$)/.exec(normalized);
  if (!match) return {};
  const fields = {};
  for (const line of match[1].split("\n")) {
    const colon = line.indexOf(":");
    if (colon < 1) continue;
    const key = line.slice(0, colon).trim();
    const value = line.slice(colon + 1).trim();
    if (key) fields[key] = value;
  }
  return fields;
}

export function parseIssueNumber(value) {
  if (typeof value === "number") {
    return Number.isInteger(value) && value > 0 ? value : null;
  }
  if (typeof value !== "string") return null;
  const trimmed = value.trim();
  if (!/^[1-9]\d*$/.test(trimmed)) return null;
  const parsed = Number(trimmed);
  return Number.isSafeInteger(parsed) && parsed > 0 ? parsed : null;
}

export function isDoneStatus(status) {
  return typeof status === "string" && DONE_STATUSES.has(status.trim());
}

export function isKeepOpenTask(fields) {
  if (!fields || typeof fields !== "object") return false;
  const keepOpen = String(fields["keep-open"] ?? "").trim();
  if (keepOpen && !FALSEY_KEEP_OPEN.has(keepOpen.toLowerCase())) return true;
  return typeof fields.status === "string" && WAIT_STATUS.test(fields.status.trim());
}

export function extractClosingIssuesFromChanges(changes, readAt, { keepOpen = [] } = {}) {
  const issues = new Set();
  const kept = new Set(keepOpen.map(parseIssueNumber).filter((number) => number !== null));
  for (const { status, path: rawPath } of changes) {
    const file = rawPath.replaceAll("\\", "/");
    if (ARCHIVE_TASK_FILE.test(file)) {
      if (status !== "A") continue;
      const fields = parseTaskFrontmatter(readAt("head", file));
      const issue = parseIssueNumber(fields.issue);
      if (issue === null) continue;
      if (isKeepOpenTask(fields)) kept.add(issue);
      else issues.add(issue);
      continue;
    }
    if (ACTIVE_TASK_FILE.test(file)) {
      if (status !== "A" && status !== "M") continue;
      const headFields = parseTaskFrontmatter(readAt("head", file));
      const issue = parseIssueNumber(headFields.issue);
      if (issue !== null && isKeepOpenTask(headFields)) {
        kept.add(issue);
        continue;
      }
      if (!isDoneStatus(headFields.status)) continue;
      if (status === "M") {
        const baseFields = parseTaskFrontmatter(readAt("base", file));
        if (isDoneStatus(baseFields.status)) continue;
      }
      if (issue !== null) issues.add(issue);
    }
  }
  return [...issues].filter((issue) => !kept.has(issue)).sort((a, b) => a - b);
}

export function parseNameStatus(output) {
  const changes = [];
  for (const raw of String(output ?? "").replace(/\r\n/g, "\n").split("\n")) {
    const line = raw.trimEnd();
    if (!line) continue;
    const tab = line.indexOf("\t");
    if (tab < 1) continue;
    const status = line.slice(0, tab).trim().charAt(0);
    const file = line.slice(tab + 1).trim();
    if (status && file) changes.push({ status, path: file });
  }
  return changes;
}

export function closingIssues(rev = "HEAD", base = `origin/${INTEGRATION_BRANCH}`, cwd = process.cwd(), options = {}) {
  const diff = tryGit(["-c", "core.quotepath=false", "diff", "--name-status", "--no-renames", `${base}...${rev}`], cwd);
  if (!diff.ok || !diff.out) return [];
  const changes = parseNameStatus(diff.out);
  if (!changes.length) return [];
  const mergeBase = tryGit(["merge-base", base, rev], cwd);
  const baseRef = mergeBase.ok && mergeBase.out ? mergeBase.out : base;
  return extractClosingIssuesFromChanges(changes, (side, file) => {
    const ref = side === "base" ? baseRef : rev;
    const shown = tryGit(["show", `${ref}:${file}`], cwd);
    return shown.ok ? shown.out : null;
  }, options);
}
