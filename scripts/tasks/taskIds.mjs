import { execFile } from "node:child_process";
import { closeSync, constants, existsSync, mkdirSync, openSync, writeFileSync } from "node:fs";
import path from "node:path";
import { promisify } from "node:util";
import { formatTask, isTaskId, placeholderTask } from "./taskFile.mjs";
import { ghJson } from "./taskIssues.mjs";
import { peerTasks } from "./taskPeers.mjs";
import { TASKS_DIR, findTask, readEntries, taskPath } from "./taskRepo.mjs";

const exec = promisify(execFile);
const GIT_TIMEOUT_MS = 30_000;
export const OPEN_ISSUE_LIMIT = 1000;
export const CLOSED_ISSUE_LIMIT = 1000;
export const RECENT_CLOSED_DAYS = 30;
export const OPEN_PR_LIMIT = 200;
const DAY_MS = 86_400_000;
const MAX_RESERVE_ATTEMPTS = 200;
const TITLE_ID = /\[([A-Z][0-9]+[a-z]?(?:\.[0-9]+)*)\]/g;

export function recentClosedSince(now = new Date(), days = RECENT_CLOSED_DAYS) {
  return new Date(now.getTime() - days * DAY_MS).toISOString().slice(0, 10);
}

export async function runGit(root, args) {
  const { stdout } = await exec("git", ["-C", root, ...args], {
    encoding: "utf8", maxBuffer: 64 * 1024 * 1024, timeout: GIT_TIMEOUT_MS, windowsHide: true,
  });
  return stdout;
}

function reason(error) {
  if (error?.killed) return "超时";
  if (error?.code === "ENOENT") return "找不到命令";
  return `${error?.stderr || error?.message || error}`.split("\n").map((line) => line.trim()).find(Boolean) ?? "原因不明";
}

function lines(text) {
  return String(text ?? "").replace(/\r/g, "").split("\n").map((line) => line.trim()).filter(Boolean);
}

export function idsInPaths(text) {
  return lines(text)
    .map((file) => new RegExp(`^${TASKS_DIR}/(?:.+/)?([^/]+)\\.md$`).exec(file)?.[1])
    .filter((id) => id && isTaskId(id));
}

export function idsInTitles(issues, skipIssue) {
  const found = [];
  for (const { number, title } of issues) {
    if (number === skipIssue) continue;
    for (const match of String(title ?? "").matchAll(TITLE_ID)) found.push({ id: match[1], where: `#${number}` });
  }
  return found;
}

async function scanRef(root, ref, { git, warn, note }) {
  try {
    note(idsInPaths(await git(root, ["ls-tree", "-r", "--name-only", ref, TASKS_DIR])), ref);
  } catch (error) {
    warn(`[tasks] 读不了 ${ref} 上的任务（${reason(error)}）`);
  }
}

export async function usedIds(root, { git = runGit, gh = ghJson, warn = console.warn, skipIssue, skipLocalId, now = new Date() } = {}) {
  const used = new Map();
  const note = (ids, where) => {
    for (const id of ids) if (!used.has(id)) used.set(id, where);
  };
  note(readEntries(root).map((entry) => entry.id).filter((id) => isTaskId(id) && id !== skipLocalId), "本地");
  note(peerTasks(root).map((task) => task.fields.id), "另一台机器");
  try {
    await git(root, [
      "fetch", "-q", "--prune", "origin",
      "+refs/heads/main:refs/remotes/origin/main",
      "+refs/heads/land/*:refs/remotes/origin/land/*",
      "+refs/heads/try/*:refs/remotes/origin/try/*",
    ]);
  } catch (error) {
    warn(`[tasks] git fetch 失败（${reason(error)}），远端分支按上次取到的算`);
  }
  let refs = [];
  try {
    refs = lines(await git(root, [
      "for-each-ref", "--format=%(refname:short)",
      "refs/remotes/origin/main", "refs/remotes/origin/land/", "refs/remotes/origin/try/", "refs/remotes/peer/main",
    ]));
    refs.sort((a, b) => (a === "origin/main" ? -1 : b === "origin/main" ? 1 : a.localeCompare(b)));
  } catch (error) {
    warn(`[tasks] 列不出远端分支（${reason(error)}），只算本地的任务文件`);
  }
  const scanned = new Set();
  for (const ref of refs) {
    scanned.add(ref);
    await scanRef(root, ref, { git, warn, note });
  }
  const openLandHeads = new Set();
  try {
    const since = recentClosedSince(now);
    const [open, closed] = await Promise.all([
      gh(["issue", "list", "--state", "open", "--limit", String(OPEN_ISSUE_LIMIT), "--json", "number,title"]),
      gh(["issue", "list", "--state", "closed", "--search", `closed:>=${since}`, "--limit", String(CLOSED_ISSUE_LIMIT), "--json", "number,title"]),
    ]);
    for (const { id, where } of idsInTitles([...open, ...closed], skipIssue)) note([id], where);
    try {
      const openPrs = await gh(["pr", "list", "--state", "open", "--limit", String(OPEN_PR_LIMIT), "--json", "number,title,headRefName"]);
      for (const pr of Array.isArray(openPrs) ? openPrs : []) {
        const head = String(pr?.headRefName ?? "").trim();
        if (head.startsWith("land/")) openLandHeads.add(head);
      }
    } catch (error) {
      warn(`[tasks] 读不到开着的 PR（${reason(error)}），只按已取到的远端分支算`);
    }
  } catch (error) {
    warn(`[tasks] 读不到 GitHub issue（${reason(error)}），另一台机器还没推的任务看不到`);
  }
  for (const head of openLandHeads) {
    const ref = `origin/${head}`;
    if (scanned.has(ref)) continue;
    try {
      await git(root, ["fetch", "-q", "origin", `+refs/heads/${head}:refs/remotes/${ref}`]);
      scanned.add(ref);
      await scanRef(root, ref, { git, warn, note });
    } catch (error) {
      warn(`[tasks] 取不到开着 PR 的分支 ${head}（${reason(error)}）`);
    }
  }
  return used;
}

export async function verifyIssueTitleId(id, issueNumber, { gh = ghJson, warn = console.warn } = {}) {
  const number = Number(issueNumber);
  if (!Number.isInteger(number) || number <= 0) return;
  let issue;
  try {
    issue = await gh(["issue", "view", String(number), "--json", "number,title"]);
  } catch (error) {
    warn(`[tasks] 读不到 issue #${number} 标题（${reason(error)}），跳过编号一致性校验`);
    return;
  }
  const found = idsInTitles([{ number: issue?.number ?? number, title: issue?.title ?? "" }]);
  if (found.length === 0) {
    warn(`[tasks] issue #${number} 标题里没有 [${id}]；若是自己新建的任务，请在标题前加上 [${id}] 以防跨机撞号`);
    return;
  }
  if (!found.some((entry) => entry.id === id)) {
    const listed = found.map((entry) => `[${entry.id}]`).join("、");
    throw new Error(`issue #${number} 的标题编号是 ${listed}，和要建的 ${id} 不一致；请核对 --issue 或修改 issue 标题`);
  }
}

function largest(ids, pattern) {
  let max = 0;
  for (const id of ids) {
    const number = Number(pattern.exec(id)?.[1] ?? 0);
    if (number > max) max = number;
  }
  return max;
}

export function nextId(prefix, used) {
  const ids = [...used.keys()];
  if (/^[A-Z]$/.test(prefix)) return `${prefix}${largest(ids, new RegExp(`^${prefix}([0-9]+)`)) + 1}`;
  const parent = prefix.replaceAll(".", "\\.");
  return `${prefix}.${largest(ids, new RegExp(`^${parent}\\.([0-9]+)(?:\\.|$)`)) + 1}`;
}

export function parseAddTarget(raw) {
  const value = String(raw ?? "");
  if (/^[A-Z]$/.test(value)) return { mode: "group", prefix: value };
  if (value.endsWith(".next")) {
    const prefix = value.slice(0, -5);
    if (isTaskId(prefix)) return { mode: "child", prefix };
  }
  if (isTaskId(value)) return { mode: "exact", id: value };
  return null;
}

export function createFileExclusive(file, text) {
  mkdirSync(path.dirname(file), { recursive: true });
  const fd = openSync(file, constants.O_CREAT | constants.O_EXCL | constants.O_WRONLY, 0o666);
  try {
    writeFileSync(fd, text, "utf8");
  } finally {
    closeSync(fd);
  }
}

export function reserveNextId(root, prefix, used, { parent, content } = {}) {
  const claimed = new Map(used);
  const resolvedParent = parent ?? (prefix.length > 1 && findTask(root, prefix) ? prefix : undefined);
  for (let attempt = 0; attempt < MAX_RESERVE_ATTEMPTS; attempt += 1) {
    const id = nextId(prefix, claimed);
    const relative = taskPath(id, false);
    const active = path.join(root, relative);
    const archived = path.join(root, taskPath(id, true));
    if (existsSync(archived)) {
      claimed.set(id, "本地");
      continue;
    }
    const text = typeof content === "function" ? content(id) : formatTask(placeholderTask(id, resolvedParent));
    try {
      createFileExclusive(active, text);
      return { id, file: relative };
    } catch (error) {
      if (error?.code === "EEXIST") {
        claimed.set(id, "本地");
        continue;
      }
      throw error;
    }
  }
  throw new Error(`连续 ${MAX_RESERVE_ATTEMPTS} 次占位都撞到已有文件，检查 ${TASKS_DIR}/${prefix[0]}/`);
}
