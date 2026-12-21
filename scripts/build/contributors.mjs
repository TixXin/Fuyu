import { spawnSync } from "node:child_process";
import { copyFileSync, existsSync, mkdirSync, mkdtempSync, readdirSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import path from "node:path";
import { fileURLToPath } from "node:url";

const here = path.dirname(fileURLToPath(import.meta.url));
const ROOT = path.resolve(here, "..", "..");
const REPO = "TixXin/fuyu";
const MAINTAINER_LOGIN = "tixxin";
const NOTES_PATH = path.join(here, "contributors-notes.json");
const DATA_DIR = path.join(ROOT, "src", "desktop", "ui", "features", "updater", "contributors", "data");
const OUTPUT_PATH = path.join(DATA_DIR, "contributors.json");
const AVATARS_DIR = path.join(DATA_DIR, "avatars");
const OFFICIAL_PLUGINS_DIR = path.join(ROOT, "plugins", "v3", "official");
const AVATAR_CONCURRENCY = 6;

function safeFileSegment(value) {
  return String(value).replace(/[^a-zA-Z0-9._-]/g, "_");
}

function isBotAccount(user) {
  if (!user || typeof user.login !== "string" || !user.login.trim()) return true;
  if (user.type === "Bot") return true;
  return user.login.toLowerCase().includes("[bot]");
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

function toIsoDate(value) {
  if (typeof value !== "string") return "";
  const match = value.match(/^(\d{4}-\d{2}-\d{2})/);
  return match ? match[1] : "";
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

function fetchGitHubData() {
  const repoInfo = ghJson(`repos/${REPO}`);
  const rawContributors = ghJson(`repos/${REPO}/contributors?per_page=100`, { paginate: true });
  const rawIssues = ghJson(`repos/${REPO}/issues?state=all&per_page=100`, { paginate: true });

  const issueStats = new Map();
  let totalIssues = 0;
  for (const item of rawIssues) {
    if (!item || item.pull_request) continue;
    totalIssues += 1;
    const user = item.user;
    if (isBotAccount(user)) continue;
    const login = user.login.trim();
    const key = login.toLowerCase();
    if (key === MAINTAINER_LOGIN) continue;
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
      firstDate: fetchFirstCommitDate(login),
    });
  }

  const reporters = [];
  for (const [key, info] of issueStats.entries()) {
    if (codeLogins.has(key)) continue;
    reporters.push(info);
  }
  reporters.sort((a, b) => b.issues - a.issues || a.login.toLowerCase().localeCompare(b.login.toLowerCase()));

  const totalCommits = codeRaw.reduce((sum, item) => sum + item.commits, 0);
  const officialPlugins = existsSync(OFFICIAL_PLUGINS_DIR)
    ? readdirSync(OFFICIAL_PLUGINS_DIR, { withFileTypes: true }).filter((entry) => entry.isDirectory()).length
    : 0;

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

function readPreviousGroupMembers() {
  if (!existsSync(OUTPUT_PATH)) return [];
  try {
    const parsed = JSON.parse(readFileSync(OUTPUT_PATH, "utf8"));
    return Array.isArray(parsed?.groupMembers) ? parsed.groupMembers : [];
  } catch {
    return [];
  }
}

function fetchGroupMembers() {
  const previous = readPreviousGroupMembers();
  const tempDir = mkdtempSync(path.join(tmpdir(), "fuyu-fuxi-avatars-"));
  try {
    const res = spawnSync("fuxi-fb", ["contributors", "--json", "--avatars-dir", tempDir], {
      encoding: "utf8",
      maxBuffer: 10 * 1024 * 1024,
    });
    if (res.error) {
      console.warn(`[contributors] warning: fuxi-fb unavailable (${res.error.message}); keeping ${previous.length} previous group member(s).`);
      return { members: previous, refreshed: false };
    }
    if (res.status !== 0) {
      const detail = (res.stderr || res.stdout || "").trim().split(/\r?\n/)[0] || `exit ${res.status}`;
      console.warn(`[contributors] warning: fuxi-fb contributors failed (${detail}); keeping ${previous.length} previous group member(s).`);
      return { members: previous, refreshed: false };
    }
    let parsed;
    try {
      parsed = JSON.parse(res.stdout || "null");
    } catch (error) {
      console.warn(`[contributors] warning: could not parse fuxi-fb JSON (${error instanceof Error ? error.message : error}); keeping ${previous.length} previous group member(s).`);
      return { members: previous, refreshed: false };
    }
    if (!parsed || !Array.isArray(parsed.members)) {
      console.warn(`[contributors] warning: unexpected fuxi-fb payload; keeping ${previous.length} previous group member(s).`);
      return { members: previous, refreshed: false };
    }
    mkdirSync(AVATARS_DIR, { recursive: true });
    const members = [];
    const seen = new Set();
    for (const raw of parsed.members) {
      if (!raw || typeof raw !== "object") continue;
      const id = typeof raw.id === "string" ? raw.id.trim() : "";
      const name = typeof raw.name === "string" ? raw.name.trim() : "";
      if (!id || !name || seen.has(id)) continue;
      seen.add(id);
      const feedback = typeof raw.feedback === "number" && Number.isFinite(raw.feedback) && raw.feedback > 0
        ? Math.floor(raw.feedback)
        : 1;
      const firstDate = toIsoDate(raw.first_seen);
      let avatar = null;
      if (typeof raw.avatar === "string" && raw.avatar.trim()) {
        const srcPath = path.join(tempDir, path.basename(raw.avatar.trim()));
        if (existsSync(srcPath)) {
          const targetName = `wx-${safeFileSegment(id)}.jpg`;
          copyFileSync(srcPath, path.join(AVATARS_DIR, targetName));
          avatar = targetName;
        }
      }
      members.push({ id, name, feedback, firstDate, avatar });
    }
    members.sort((a, b) => b.feedback - a.feedback || a.name.localeCompare(b.name, "zh-CN"));
    return { members, refreshed: true };
  } finally {
    rmSync(tempDir, { recursive: true, force: true });
  }
}

async function downloadGitHubAvatars(logins) {
  mkdirSync(AVATARS_DIR, { recursive: true });
  const results = new Map();
  const queue = [...new Set(logins)];
  const workers = Array.from({ length: Math.min(AVATAR_CONCURRENCY, queue.length) }, async () => {
    while (queue.length > 0) {
      const login = queue.shift();
      const fileName = `gh-${safeFileSegment(login)}.png`;
      const target = path.join(AVATARS_DIR, fileName);
      const url = `https://github.com/${encodeURIComponent(login)}.png?size=96`;
      try {
        const res = await fetch(url, { headers: { "User-Agent": "fuyu-contributors-build" } });
        if (!res.ok) throw new Error(`HTTP ${res.status}`);
        const bytes = Buffer.from(await res.arrayBuffer());
        if (bytes.length === 0) throw new Error("empty body");
        writeFileSync(target, bytes);
        results.set(login, fileName);
      } catch (error) {
        if (existsSync(target)) {
          results.set(login, fileName);
        } else {
          console.warn(`[contributors] warning: avatar download failed for ${login}: ${error instanceof Error ? error.message : error}`);
          results.set(login, null);
        }
      }
    }
  });
  await Promise.all(workers);
  return results;
}

function pruneUnusedAvatars(usedFiles, pruneWx) {
  if (!existsSync(AVATARS_DIR)) return;
  for (const name of readdirSync(AVATARS_DIR)) {
    if (name.startsWith("gh-") && !usedFiles.has(name)) {
      rmSync(path.join(AVATARS_DIR, name), { force: true });
    }
    if (pruneWx && name.startsWith("wx-") && !usedFiles.has(name)) {
      rmSync(path.join(AVATARS_DIR, name), { force: true });
    }
  }
}

function lookupNote(map, login) {
  if (!map || typeof map !== "object") return null;
  if (login in map) return map[login];
  const lower = login.toLowerCase();
  for (const [key, value] of Object.entries(map)) {
    if (key.toLowerCase() === lower) return value;
  }
  return null;
}

function tierRank(tier) {
  if (tier === "origin") return 0;
  if (tier === "maintainer") return 1;
  if (tier === "core") return 2;
  return 3;
}

async function main() {
  const notes = JSON.parse(readFileSync(NOTES_PATH, "utf8"));
  const gh = fetchGitHubData();
  const groupResult = fetchGroupMembers();

  const allGitHubLogins = [
    ...gh.codeRaw.map((item) => item.login),
    ...gh.reporters.map((item) => item.login),
  ];
  const avatarMap = await downloadGitHubAvatars(allGitHubLogins);

  const codeContributors = gh.codeRaw.map((item) => {
    const note = lookupNote(notes.codeNotes, item.login);
    const tier = note?.tier || "code";
    const entry = {
      id: item.login,
      login: item.login,
      tier,
      commits: item.commits,
      issues: item.issues,
      firstDate: item.firstDate,
      avatar: avatarMap.get(item.login) ?? null,
      types: Array.isArray(note?.types) && note.types.length > 0 ? note.types : ["code"],
    };
    if (note?.role) entry.role = note.role;
    if (note?.summary) entry.summary = note.summary;
    return entry;
  });

  codeContributors.sort((a, b) =>
    tierRank(a.tier) - tierRank(b.tier)
    || b.commits - a.commits
    || a.login.toLowerCase().localeCompare(b.login.toLowerCase()),
  );

  const reporters = gh.reporters.map((item) => {
    const note = lookupNote(notes.reporterNotes, item.login);
    const entry = {
      id: item.login,
      login: item.login,
      issues: item.issues,
      firstDate: item.firstDate,
      avatar: avatarMap.get(item.login) ?? null,
      types: Array.isArray(note?.types) && note.types.length > 0 ? note.types : ["feedback"],
    };
    if (note?.summary) entry.summary = note.summary;
    return entry;
  });

  const usedAvatars = new Set([
    ...codeContributors.map((item) => item.avatar),
    ...reporters.map((item) => item.avatar),
    ...groupResult.members.map((item) => item.avatar),
  ].filter(Boolean));
  pruneUnusedAvatars(usedAvatars, groupResult.refreshed);

  const payload = {
    version: 1,
    generatedAt: new Date().toISOString().slice(0, 10),
    stats: gh.stats,
    codeContributors,
    reporters,
    groupMembers: groupResult.members,
    milestones: Array.isArray(notes.milestones) ? notes.milestones : [],
    bots: Array.isArray(notes.bots) ? notes.bots : [],
    community: notes.community ?? { "zh-CN": "", en: "" },
  };

  mkdirSync(DATA_DIR, { recursive: true });
  writeFileSync(OUTPUT_PATH, `${JSON.stringify(payload, null, 2)}\n`);
  console.log(
    `[contributors] wrote ${codeContributors.length} code contributor(s), ${reporters.length} reporter(s), ${groupResult.members.length} group member(s) -> ${path.relative(ROOT, OUTPUT_PATH)}`,
  );
}

await main();
