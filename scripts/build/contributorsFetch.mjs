import { spawnSync } from "node:child_process";
import { existsSync, mkdirSync, mkdtempSync, readdirSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import path from "node:path";

export const REPO = "TixXin/fuyu";
export const MAINTAINER_LOGIN = "tixxin";
const AVATAR_CONCURRENCY = 6;

export function safeFileSegment(value) {
  return String(value).replace(/[^a-zA-Z0-9._-]/g, "_");
}

function isBotAccount(user) {
  if (!user || typeof user.login !== "string" || !user.login.trim()) return true;
  if (user.type === "Bot") return true;
  return user.login.toLowerCase().includes("[bot]");
}

function toIsoDate(value) {
  if (typeof value !== "string") return "";
  const match = value.match(/^(\d{4}-\d{2}-\d{2})/);
  return match ? match[1] : "";
}

function ghJson(endpoint, { paginate = false } = {}) {
  const args = ["api", endpoint];
  if (paginate) args.push("--paginate", "--slurp");
  const res = spawnSync("gh", args, { encoding: "utf8", maxBuffer: 50 * 1024 * 1024 });
  if (res.error) throw res.error;
  if (res.status !== 0) {
    throw new Error(`gh api ${endpoint} failed (${res.status}): ${(res.stderr || "").trim()}`);
  }
  const parsed = JSON.parse(res.stdout || "null");
  if (!paginate) return parsed;
  if (!Array.isArray(parsed)) return [];
  return parsed.flatMap((page) => (Array.isArray(page) ? page : []));
}

function fetchFirstCommitDate(login) {
  const query = `repos/${REPO}/commits?author=${encodeURIComponent(login)}&per_page=1`;
  const first = spawnSync("gh", ["api", "-i", query], { encoding: "utf8", maxBuffer: 2 * 1024 * 1024 });
  if (first.status !== 0 || !first.stdout) return "";
  const sep = first.stdout.indexOf("\r\n\r\n");
  const altSep = first.stdout.indexOf("\n\n");
  const splitAt = sep !== -1 ? sep : altSep;
  if (splitAt === -1) return "";
  const headers = first.stdout.slice(0, splitAt);
  const body = first.stdout.slice(splitAt).trim();
  const lastMatch = headers.match(/<[^>]*[?&]page=(\d+)[^>]*>;\s*rel="last"/i);
  if (lastMatch) {
    const lastPage = Number(lastMatch[1]);
    if (Number.isFinite(lastPage) && lastPage > 1) {
      try {
        const lastCommits = ghJson(`${query}&page=${lastPage}`);
        const item = Array.isArray(lastCommits) ? lastCommits[0] : null;
        const date = toIsoDate(item?.commit?.author?.date || item?.commit?.committer?.date);
        if (date) return date;
      } catch {}
    }
  }
  try {
    const commits = JSON.parse(body);
    const item = Array.isArray(commits) ? commits[0] : null;
    return toIsoDate(item?.commit?.author?.date || item?.commit?.committer?.date);
  } catch {
    return "";
  }
}

export function aggregateGitHubData({ repoInfo, rawContributors, rawIssues, officialPlugins, firstCommitDate = fetchFirstCommitDate }) {
  const issueStats = new Map();
  let totalIssues = 0;
  for (const item of rawIssues) {
    if (!item || item.pull_request) continue;
    const user = item.user;
    if (isBotAccount(user)) continue;
    const login = user.login.trim();
    const key = login.toLowerCase();
    if (key === MAINTAINER_LOGIN) continue;
    totalIssues += 1;
    const date = toIsoDate(item.created_at);
    const prev = issueStats.get(key);
    if (prev) {
      prev.issues += 1;
      if (date && (!prev.firstDate || date < prev.firstDate)) prev.firstDate = date;
    } else {
      issueStats.set(key, { login, issues: 1, firstDate: date });
    }
  }

  const codeLogins = new Set();
  const codeRaw = [];
  for (const item of rawContributors) {
    if (isBotAccount(item)) continue;
    const login = item.login.trim();
    const key = login.toLowerCase();
    if (codeLogins.has(key)) continue;
    codeLogins.add(key);
    const commits = Number(item.contributions) || 0;
    const issueInfo = issueStats.get(key);
    codeRaw.push({
      login,
      commits,
      issues: issueInfo ? issueInfo.issues : 0,
      firstDate: firstCommitDate(login),
    });
  }

  const reporters = [];
  for (const [key, info] of issueStats.entries()) {
    if (codeLogins.has(key)) continue;
    reporters.push(info);
  }
  reporters.sort((a, b) => b.issues - a.issues || a.login.toLowerCase().localeCompare(b.login.toLowerCase()));

  const totalCommits = codeRaw.reduce((sum, item) => sum + item.commits, 0);

  return {
    stats: {
      stars: Number(repoInfo?.stargazers_count) || 0,
      forks: Number(repoInfo?.forks_count) || 0,
      officialPlugins,
      totalCommits,
      totalIssues,
    },
    codeRaw,
    reporters,
  };
}

export function fetchGitHubData(officialPluginsDir) {
  const repoInfo = ghJson(`repos/${REPO}`);
  const rawContributors = ghJson(`repos/${REPO}/contributors?per_page=100`, { paginate: true });
  const rawIssues = ghJson(`repos/${REPO}/issues?state=all&per_page=100`, { paginate: true });
  const officialPlugins = existsSync(officialPluginsDir)
    ? readdirSync(officialPluginsDir, { withFileTypes: true }).filter((entry) => entry.isDirectory()).length
    : 0;
  return aggregateGitHubData({ repoInfo, rawContributors, rawIssues, officialPlugins });
}

function writeFileIfChanged(target, bytes) {
  if (existsSync(target)) {
    const existing = readFileSync(target);
    if (Buffer.compare(existing, bytes) === 0) return false;
  }
  writeFileSync(target, bytes);
  return true;
}

export const GROUP_MEMBER_ID_RE = /^g-[0-9a-f]{8,}$/;

export function fetchGroupMembers(previousMembers, { dryRun = false, avatarsDir, spawn = spawnSync, warn = console.warn, isExcluded = () => false } = {}) {
  const tempDir = mkdtempSync(path.join(tmpdir(), "fuyu-fuxi-avatars-"));
  try {
    const res = spawn("fuxi-fb", ["contributors", "--json", "--avatars-dir", tempDir], {
      encoding: "utf8",
      maxBuffer: 10 * 1024 * 1024,
    });
    if (res.error) {
      warn(`[contributors] warning: fuxi-fb unavailable (${res.error.message}); keeping ${previousMembers.length} previous group member(s).`);
      return { members: previousMembers, refreshed: false };
    }
    if (res.status !== 0) {
      const detail = (res.stderr || res.stdout || "").trim().split(/\r?\n/)[0] || `exit ${res.status}`;
      warn(`[contributors] warning: fuxi-fb contributors failed (${detail}); keeping ${previousMembers.length} previous group member(s).`);
      return { members: previousMembers, refreshed: false };
    }
    let parsed;
    try {
      parsed = JSON.parse(res.stdout || "null");
    } catch (error) {
      warn(`[contributors] warning: could not parse fuxi-fb JSON (${error instanceof Error ? error.message : error}); keeping ${previousMembers.length} previous group member(s).`);
      return { members: previousMembers, refreshed: false };
    }
    if (!parsed || !Array.isArray(parsed.members)) {
      warn(`[contributors] warning: unexpected fuxi-fb payload; keeping ${previousMembers.length} previous group member(s).`);
      return { members: previousMembers, refreshed: false };
    }
    const members = [];
    const avatarFiles = new Map();
    const seen = new Set();
    let invalidIds = 0;
    for (const raw of parsed.members) {
      if (!raw || typeof raw !== "object") continue;
      const id = typeof raw.id === "string" ? raw.id.trim() : "";
      const name = typeof raw.name === "string" ? raw.name.trim() : "";
      if (!id || !name || seen.has(id)) continue;
      seen.add(id);
      if (!GROUP_MEMBER_ID_RE.test(id)) {
        invalidIds += 1;
        continue;
      }
      if (isExcluded(id, name)) continue;
      const feedback = typeof raw.feedback === "number" && Number.isFinite(raw.feedback) && raw.feedback > 0
        ? Math.floor(raw.feedback)
        : 1;
      const firstDate = toIsoDate(raw.first_seen);
      let avatar = null;
      if (typeof raw.avatar === "string" && raw.avatar.trim()) {
        const srcPath = path.join(tempDir, path.basename(raw.avatar.trim()));
        if (existsSync(srcPath)) {
          const targetName = `wx-${safeFileSegment(id)}.jpg`;
          if (!dryRun) avatarFiles.set(targetName, readFileSync(srcPath));
          avatar = targetName;
        }
      }
      members.push({ id, name, feedback, firstDate, avatar });
    }
    if (invalidIds > 0) warn(`[contributors] warning: dropped ${invalidIds} group member(s) whose id is not a hashed g-<hex> id.`);
    members.sort((a, b) => b.feedback - a.feedback || a.name.localeCompare(b.name, "zh-CN"));
    if (!dryRun && avatarFiles.size > 0 && avatarsDir) {
      mkdirSync(avatarsDir, { recursive: true });
      for (const [targetName, bytes] of avatarFiles.entries()) {
        writeFileIfChanged(path.join(avatarsDir, targetName), bytes);
      }
    }
    return { members, refreshed: true };
  } finally {
    rmSync(tempDir, { recursive: true, force: true });
  }
}

export async function downloadGitHubAvatars(logins, { dryRun = false, avatarsDir, warn = console.warn } = {}) {
  const results = new Map();
  const queue = [...new Set(logins)];
  if (dryRun) {
    for (const login of queue) {
      results.set(login, `gh-${safeFileSegment(login)}.png`);
    }
    return results;
  }
  mkdirSync(avatarsDir, { recursive: true });
  const workers = Array.from({ length: Math.min(AVATAR_CONCURRENCY, queue.length) }, async () => {
    while (queue.length > 0) {
      const login = queue.shift();
      const fileName = `gh-${safeFileSegment(login)}.png`;
      const target = path.join(avatarsDir, fileName);
      const url = `https://github.com/${encodeURIComponent(login)}.png?size=96`;
      try {
        const res = await fetch(url, { headers: { "User-Agent": "fuyu-contributors-build" } });
        if (!res.ok) throw new Error(`HTTP ${res.status}`);
        const bytes = Buffer.from(await res.arrayBuffer());
        if (bytes.length === 0) throw new Error("empty body");
        writeFileIfChanged(target, bytes);
        results.set(login, fileName);
      } catch (error) {
        if (existsSync(target)) {
          results.set(login, fileName);
        } else {
          warn(`[contributors] warning: avatar download failed for ${login}: ${error instanceof Error ? error.message : error}`);
          results.set(login, null);
        }
      }
    }
  });
  await Promise.all(workers);
  return results;
}

export function pruneUnusedAvatars(usedFiles, pruneWx, avatarsDir, forceRemove = new Set()) {
  if (!existsSync(avatarsDir)) return;
  for (const name of readdirSync(avatarsDir)) {
    if (forceRemove.has(name)) {
      rmSync(path.join(avatarsDir, name), { force: true });
      continue;
    }
    if (name.startsWith("gh-") && !usedFiles.has(name)) {
      rmSync(path.join(avatarsDir, name), { force: true });
    }
    if (pruneWx && name.startsWith("wx-") && !usedFiles.has(name)) {
      rmSync(path.join(avatarsDir, name), { force: true });
    }
  }
}
