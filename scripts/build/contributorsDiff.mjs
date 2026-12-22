import { spawnSync } from "node:child_process";

export const COMMIT_SUBJECT = "chore(contributors): refresh contributor data";
export const DATA_REL_DIR = "src/desktop/ui/features/updater/contributors/data";

export function parseContributorsArgs(argv = []) {
  let dryRun = false;
  let commit = false;
  let help = false;
  for (const arg of argv) {
    if (arg === "--dry-run") dryRun = true;
    else if (arg === "--commit") commit = true;
    else if (arg === "-h" || arg === "--help") help = true;
    else return { error: `Unknown argument: ${arg}` };
  }
  return { dryRun, commit, help };
}

export function contributorsUsage() {
  return [
    "Usage: pnpm contributors:update [--dry-run] [--commit]",
    "",
    "  --dry-run   Print contributor and stat changes without writing files",
    "  --commit    Commit changes under src/desktop/ui/features/updater/contributors/data/",
  ].join("\n");
}

function sumGroupFeedback(dataset) {
  const members = Array.isArray(dataset?.groupMembers) ? dataset.groupMembers : [];
  return members.reduce((sum, item) => sum + (Number(item?.feedback) || 0), 0);
}

function diffByKey(prevList, nextList, keyOf, labelOf) {
  const prevMap = new Map();
  for (const item of Array.isArray(prevList) ? prevList : []) {
    const key = keyOf(item);
    if (key) prevMap.set(key, labelOf(item));
  }
  const nextMap = new Map();
  for (const item of Array.isArray(nextList) ? nextList : []) {
    const key = keyOf(item);
    if (key) nextMap.set(key, labelOf(item));
  }
  const added = [];
  for (const [key, label] of nextMap.entries()) {
    if (!prevMap.has(key)) added.push(label);
  }
  const removed = [];
  for (const [key, label] of prevMap.entries()) {
    if (!nextMap.has(key)) removed.push(label);
  }
  return { added, removed };
}

function comparableJson(dataset) {
  if (!dataset || typeof dataset !== "object") return "";
  const { generatedAt: _ignored, ...rest } = dataset;
  return JSON.stringify(rest);
}

export function computeContributorsDiff(previous, next) {
  const code = diffByKey(
    previous?.codeContributors,
    next?.codeContributors,
    (item) => String(item?.login ?? "").toLowerCase(),
    (item) => String(item?.login ?? ""),
  );
  const reporters = diffByKey(
    previous?.reporters,
    next?.reporters,
    (item) => String(item?.login ?? "").toLowerCase(),
    (item) => String(item?.login ?? ""),
  );
  const groupMembers = diffByKey(
    previous?.groupMembers,
    next?.groupMembers,
    (item) => String(item?.id ?? ""),
    (item) => String(item?.name ?? item?.id ?? ""),
  );

  const metricSpecs = [
    ["stars", "GitHub stars", Number(previous?.stats?.stars) || 0, Number(next?.stats?.stars) || 0],
    ["forks", "GitHub forks", Number(previous?.stats?.forks) || 0, Number(next?.stats?.forks) || 0],
    ["officialPlugins", "Official plugins", Number(previous?.stats?.officialPlugins) || 0, Number(next?.stats?.officialPlugins) || 0],
    ["totalCommits", "Total commits", Number(previous?.stats?.totalCommits) || 0, Number(next?.stats?.totalCommits) || 0],
    ["totalIssues", "Community issues", Number(previous?.stats?.totalIssues) || 0, Number(next?.stats?.totalIssues) || 0],
    ["groupFeedback", "Group feedback", sumGroupFeedback(previous), sumGroupFeedback(next)],
    ["codeCount", "Code contributors", previous?.codeContributors?.length ?? 0, next?.codeContributors?.length ?? 0],
    ["reporterCount", "Issue reporters", previous?.reporters?.length ?? 0, next?.reporters?.length ?? 0],
    ["groupCount", "Group members", previous?.groupMembers?.length ?? 0, next?.groupMembers?.length ?? 0],
  ];

  const statsChanges = metricSpecs
    .filter(([, , before, after]) => before !== after)
    .map(([key, label, before, after]) => ({ key, label, before, after }));

  const dataChanged = comparableJson(previous) !== comparableJson(next);
  const hasAdded = code.added.length > 0 || reporters.added.length > 0 || groupMembers.added.length > 0;
  const hasRemoved = code.removed.length > 0 || reporters.removed.length > 0 || groupMembers.removed.length > 0;

  return {
    dataChanged,
    hasAdded,
    hasRemoved,
    added: { code: code.added, reporters: reporters.added, groupMembers: groupMembers.added },
    removed: { code: code.removed, reporters: reporters.removed, groupMembers: groupMembers.removed },
    statsChanges,
  };
}

export function formatDiffSummary(diff, { dryRun = false } = {}) {
  const prefix = dryRun ? "[contributors] dry-run:" : "[contributors]";
  const lines = [];
  if (!diff.dataChanged) {
    lines.push(`${prefix} no data changes.`);
    return lines;
  }
  lines.push(`${prefix} changes detected:`);
  if (diff.added.code.length > 0) lines.push(`  + code contributors (${diff.added.code.length}): ${diff.added.code.join(", ")}`);
  if (diff.added.reporters.length > 0) lines.push(`  + issue reporters (${diff.added.reporters.length}): ${diff.added.reporters.join(", ")}`);
  if (diff.added.groupMembers.length > 0) lines.push(`  + group members (${diff.added.groupMembers.length}): ${diff.added.groupMembers.join(", ")}`);
  if (diff.removed.code.length > 0) lines.push(`  - code contributors (${diff.removed.code.length}): ${diff.removed.code.join(", ")}`);
  if (diff.removed.reporters.length > 0) lines.push(`  - issue reporters (${diff.removed.reporters.length}): ${diff.removed.reporters.join(", ")}`);
  if (diff.removed.groupMembers.length > 0) lines.push(`  - group members (${diff.removed.groupMembers.length}): ${diff.removed.groupMembers.join(", ")}`);
  for (const item of diff.statsChanges) {
    const delta = item.after - item.before;
    const sign = delta > 0 ? `+${delta}` : String(delta);
    lines.push(`  ~ ${item.label}: ${item.before} -> ${item.after} (${sign})`);
  }
  if (!diff.hasAdded && !diff.hasRemoved && diff.statsChanges.length === 0) {
    lines.push("  ~ metadata or member details updated");
  }
  return lines;
}

export function formatCommitBody(diff, avatarChanges = 0, bannerChanges = 0) {
  const lines = [];
  if (diff.hasAdded) {
    lines.push("Added contributors:");
    if (diff.added.code.length > 0) lines.push(`- Code contributors: ${diff.added.code.join(", ")}`);
    if (diff.added.reporters.length > 0) lines.push(`- Issue reporters: ${diff.added.reporters.join(", ")}`);
    if (diff.added.groupMembers.length > 0) lines.push(`- Group members: ${diff.added.groupMembers.join(", ")}`);
  }
  if (diff.hasRemoved) {
    if (lines.length > 0) lines.push("");
    lines.push("Removed contributors:");
    if (diff.removed.code.length > 0) lines.push(`- Code contributors: ${diff.removed.code.join(", ")}`);
    if (diff.removed.reporters.length > 0) lines.push(`- Issue reporters: ${diff.removed.reporters.join(", ")}`);
    if (diff.removed.groupMembers.length > 0) lines.push(`- Group members: ${diff.removed.groupMembers.join(", ")}`);
  }
  if (diff.statsChanges.length > 0) {
    if (lines.length > 0) lines.push("");
    lines.push("Stats:");
    for (const item of diff.statsChanges) {
      lines.push(`- ${item.label}: ${item.before} -> ${item.after}`);
    }
  }
  if (lines.length === 0 && avatarChanges > 0) {
    lines.push(`Refreshed ${avatarChanges} contributor avatar file(s).`);
  }
  if (lines.length === 0 && bannerChanges > 0) {
    lines.push(`Refreshed ${bannerChanges} contributor banner file(s).`);
  }
  return lines.join("\n");
}

export function runGit(args, cwd, spawn = spawnSync) {
  const res = spawn("git", args, { cwd, encoding: "utf8", maxBuffer: 10 * 1024 * 1024 });
  if (res.error) throw res.error;
  return {
    ok: res.status === 0,
    status: res.status ?? 1,
    out: res.stdout || "",
    err: res.stderr || "",
  };
}

export function parsePorcelainZ(output) {
  const entries = [];
  const tokens = output.split("\0");
  for (let i = 0; i < tokens.length; i += 1) {
    const token = tokens[i];
    if (!token || token.length < 4) continue;
    const status = token.slice(0, 2);
    const file = token.slice(3);
    entries.push({ status, file });
    if (status.includes("R") || status.includes("C")) {
      i += 1;
    }
  }
  return entries;
}

export function listDataChanges(root, dataRelDirs = DATA_REL_DIR, spawn = spawnSync) {
  const dirs = Array.isArray(dataRelDirs) ? dataRelDirs.filter(Boolean) : [dataRelDirs];
  const res = runGit(["status", "--porcelain", "-z", "--untracked-files=all", "--", ...dirs], root, spawn);
  if (!res.ok) {
    throw new Error(`git status failed (${res.status}): ${res.err.trim()}`);
  }
  return parsePorcelainZ(res.out);
}

const pause = (ms) => Atomics.wait(new Int32Array(new SharedArrayBuffer(4)), 0, 0, ms);

export function runGitPatiently(args, cwd, { spawn = spawnSync, tries = 6, waitMs = 5000, sleep = pause } = {}) {
  for (let attempt = 1; ; attempt += 1) {
    const result = runGit(args, cwd, spawn);
    if (result.ok || attempt >= tries || !/index\.lock/.test(`${result.err}${result.out}`)) return result;
    sleep(waitMs);
  }
}

export function commitDataChanges({ root, dataRelDir = DATA_REL_DIR, extraRelDirs = [], diff, spawn = spawnSync, sleep = pause }) {
  const dirs = [dataRelDir, ...extraRelDirs].filter(Boolean);
  const changes = listDataChanges(root, dirs, spawn);
  if (changes.length === 0) {
    return { committed: false, files: [] };
  }
  const untracked = changes.filter((item) => item.status === "??").map((item) => item.file);
  if (untracked.length > 0) {
    const added = runGitPatiently(["add", "--", ...untracked], root, { spawn, sleep });
    if (!added.ok) {
      throw new Error(`git add failed (${added.status}): ${added.err.trim()}`);
    }
  }
  const allFiles = changes.map((item) => item.file);
  const avatarChanges = allFiles.filter((file) => file.includes("/avatars/")).length;
  const bannerChanges = allFiles.filter((file) => file.endsWith(".svg")).length;
  const body = formatCommitBody(diff, avatarChanges, bannerChanges);
  const args = ["commit", "-m", COMMIT_SUBJECT];
  if (body) args.push("-m", body);
  args.push("--", ...allFiles);
  const committed = runGitPatiently(args, root, { spawn, sleep });
  if (!committed.ok) {
    throw new Error(`git commit failed (${committed.status}): ${(committed.err || committed.out).trim()}`);
  }
  return { committed: true, files: allFiles, body };
}
