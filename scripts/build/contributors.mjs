import { spawnSync } from "node:child_process";
import { existsSync, mkdirSync, readFileSync, writeFileSync } from "node:fs";
import path from "node:path";
import { fileURLToPath } from "node:url";
import {
  BANNER_REL_DIR,
  generateContributorBanners,
} from "./contributorsBanner.mjs";
import {
  commitDataChanges,
  computeContributorsDiff,
  contributorsUsage,
  DATA_REL_DIR,
  formatDiffSummary,
  listDataChanges,
  parseContributorsArgs,
} from "./contributorsDiff.mjs";
import {
  aggregateGitHubData,
  downloadGitHubAvatars,
  fetchGitHubData,
  fetchGroupMembers,
  pruneUnusedAvatars,
} from "./contributorsFetch.mjs";
import { fetchPluginRepoContributors } from "./contributorsIssue.mjs";
import { ownLeftovers, readGuardState, recordFailure, recordPending, recordSuccess } from "./contributorsGuard.mjs";
import { dispatchDir } from "../mq/autolandAlert.mjs";

export { aggregateGitHubData };

const here = path.dirname(fileURLToPath(import.meta.url));
const ROOT = path.resolve(here, "..", "..");
const NOTES_PATH = path.join(here, "contributors-notes.json");
const DATA_DIR = path.join(ROOT, "src", "desktop", "ui", "features", "updater", "contributors", "data");
const OFFICIAL_PLUGINS_DIR = path.join(ROOT, "plugins", "v3", "official");

function readPreviousDataset(outputPath) {
  if (!existsSync(outputPath)) return null;
  try {
    return JSON.parse(readFileSync(outputPath, "utf8"));
  } catch {
    return null;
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

function excludedMatcher(notes) {
  const ids = new Set((Array.isArray(notes.excluded) ? notes.excluded : []).map((value) => String(value ?? "").trim().toLowerCase()).filter(Boolean));
  return (...values) => values.some((value) => value != null && ids.has(String(value).trim().toLowerCase()));
}

function buildPayload({ gh, groupMembers, avatarMap, notes, generatedAt }) {
  const isExcluded = excludedMatcher(notes);
  const codeContributors = gh.codeRaw.filter((item) => !isExcluded(item.login)).map((item) => {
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

  const reporters = gh.reporters.filter((item) => !isExcluded(item.login)).map((item) => {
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

  return {
    version: 1,
    generatedAt,
    stats: gh.stats,
    codeContributors,
    reporters,
    groupMembers: groupMembers.filter((member) => !isExcluded(member.id, member.name)),
    milestones: Array.isArray(notes.milestones) ? notes.milestones : [],
    bots: Array.isArray(notes.bots) ? notes.bots : [],
    community: notes.community ?? { "zh-CN": "", en: "" },
  };
}

export function localDate(now = new Date()) {
  const pad = (value) => String(value).padStart(2, "0");
  return `${now.getFullYear()}-${pad(now.getMonth() + 1)}-${pad(now.getDate())}`;
}

export async function runContributorsUpdate(options = {}, deps = {}) {
  if (!options.commit || options.dryRun) return updateContributors(options, deps);
  const dir = deps.stateDir ?? dispatchDir();
  const root = deps.root ?? ROOT;
  const error = deps.error ?? console.error;
  let result;
  try {
    result = await updateContributors(options, {
      ...deps,
      leftovers: readGuardState(dir).pending,
      onWritten: (files) => recordPending(dir, root, files),
    });
  } catch (err) {
    const reason = err instanceof Error ? err.message : String(err);
    error(`[contributors] error: ${reason}`);
    result = { ok: false, exitCode: 1, committed: false, reason };
  }
  if (result.ok) recordSuccess(dir);
  else recordFailure(dir, result.reason ?? "unknown failure", { ...(deps.raiseAlert ? { raise: deps.raiseAlert } : {}) });
  return result;
}

async function updateContributors(options = {}, deps = {}) {
  const { dryRun = false, commit = false } = options;
  const {
    root = ROOT,
    notesPath = NOTES_PATH,
    dataDir = DATA_DIR,
    dataRelDir = DATA_REL_DIR,
    bannerDir = path.join(root, BANNER_REL_DIR),
    bannerRelDir = BANNER_REL_DIR,
    generateBanners = generateContributorBanners,
    today = () => localDate(),
    fetchGitHub = () => fetchGitHubData(OFFICIAL_PLUGINS_DIR),
    fetchGroup = fetchGroupMembers,
    downloadAvatars = downloadGitHubAvatars,
    fetchPlugins = fetchPluginRepoContributors,
    spawn = spawnSync,
    log = console.log,
    warn = console.warn,
    error = console.error,
    leftovers = [],
    onWritten = () => {},
  } = deps;

  const outputPath = path.join(dataDir, "contributors.json");
  const avatarsDir = path.join(dataDir, "avatars");

  if (commit && !dryRun) {
    const dirty = listDataChanges(root, [dataRelDir, bannerRelDir], spawn);
    if (dirty.length > 0 && !ownLeftovers(root, dirty, leftovers)) {
      error(`[contributors] error: uncommitted changes exist under ${dataRelDir} or ${bannerRelDir}; refusing to overwrite or commit:`);
      for (const item of dirty) error(`  ${item.status} ${item.file}`);
      return { ok: false, exitCode: 1, committed: false, reason: `uncommitted changes under ${dataRelDir} or ${bannerRelDir} that this task did not write` };
    }
    if (dirty.length > 0) log(`[contributors] picking up ${dirty.length} file(s) the last unfinished run wrote.`);
  }

  const notes = JSON.parse(readFileSync(notesPath, "utf8"));
  const previous = readPreviousDataset(outputPath);
  const previousMembers = Array.isArray(previous?.groupMembers) ? previous.groupMembers : [];

  let gh;
  try {
    gh = await fetchGitHub();
  } catch (err) {
    const reason = `failed to fetch GitHub data: ${err instanceof Error ? err.message : String(err)}`;
    error(`[contributors] error: ${reason}`);
    return { ok: false, exitCode: 1, committed: false, reason };
  }

  const isExcluded = excludedMatcher(notes);
  const groupResult = await fetchGroup(previousMembers, { dryRun, avatarsDir, spawn, warn, isExcluded });
  const allGitHubLogins = [
    ...gh.codeRaw.map((item) => item.login),
    ...gh.reporters.map((item) => item.login),
  ].filter((login) => !isExcluded(login));
  const avatarMap = await downloadAvatars(allGitHubLogins, { dryRun, avatarsDir, warn });

  const candidate = buildPayload({
    gh,
    groupMembers: groupResult.members,
    avatarMap,
    notes,
    generatedAt: today(),
  });
  const diff = computeContributorsDiff(previous, candidate);

  if (dryRun) {
    for (const line of formatDiffSummary(diff, { dryRun: true })) log(line);
    if (commit) log("[contributors] dry-run: skipping write and git commit.");
    return { ok: true, exitCode: 0, diff, committed: false };
  }

  const usedAvatars = new Set([
    ...candidate.codeContributors.map((item) => item.avatar),
    ...candidate.reporters.map((item) => item.avatar),
    ...candidate.groupMembers.map((item) => item.avatar),
  ].filter(Boolean));
  const excludedAvatars = new Set([...previousMembers, ...groupResult.members]
    .filter((member) => isExcluded(member.id, member.name))
    .flatMap((member) => [member.avatar, `wx-${member.id}.jpg`])
    .filter(Boolean));
  pruneUnusedAvatars(usedAvatars, groupResult.refreshed, avatarsDir, excludedAvatars);

  if (!previous || diff.dataChanged) {
    mkdirSync(dataDir, { recursive: true });
    writeFileSync(outputPath, `${JSON.stringify(candidate, null, 2)}\n`);
  }

  let pluginContributors = [];
  try {
    const fetched = await fetchPlugins({ spawn, warn });
    pluginContributors = (Array.isArray(fetched) ? fetched : []).filter((item) => item?.login && !isExcluded(item.login));
  } catch (err) {
    warn(`[contributors] warning: plugin repo contributors unavailable, banner skips them: ${err instanceof Error ? err.message : String(err)}`);
  }

  const banners = generateBanners({
    dataset: candidate,
    avatarsDir,
    outDir: bannerDir,
    pluginContributors,
    dryRun: false,
  });

  for (const line of formatDiffSummary(diff, { dryRun: false })) log(line);
  log(
    `[contributors] ${candidate.codeContributors.length} code contributor(s), ${candidate.reporters.length} reporter(s), ${groupResult.members.length} group member(s) -> ${path.relative(root, outputPath)}`,
  );
  if (banners?.darkBytes != null) {
    log(
      `[contributors] banners -> ${path.relative(root, bannerDir)} (dark ${(banners.darkBytes / 1024).toFixed(1)} KB, light ${(banners.lightBytes / 1024).toFixed(1)} KB)`,
    );
  }

  if (!commit) {
    return { ok: true, exitCode: 0, diff, committed: false };
  }
  onWritten(listDataChanges(root, [dataRelDir, bannerRelDir], spawn).map((item) => item.file));

  const commitResult = commitDataChanges({ root, dataRelDir, extraRelDirs: [bannerRelDir], diff, spawn });
  if (!commitResult.committed) {
    log("[contributors] no file changes to commit.");
    return { ok: true, exitCode: 0, diff, committed: false };
  }
  log(`[contributors] committed ${commitResult.files.length} file(s).`);
  return { ok: true, exitCode: 0, diff, committed: true, files: commitResult.files };
}

async function main() {
  const parsed = parseContributorsArgs(process.argv.slice(2));
  if (parsed.error) {
    console.error(`[contributors] ${parsed.error}`);
    console.error(contributorsUsage());
    process.exitCode = 1;
    return;
  }
  if (parsed.help) {
    console.log(contributorsUsage());
    return;
  }
  const result = await runContributorsUpdate(parsed);
  if (!result.ok) process.exitCode = result.exitCode;
}

if (process.argv[1] && path.resolve(process.argv[1]) === fileURLToPath(import.meta.url)) {
  await main();
}
