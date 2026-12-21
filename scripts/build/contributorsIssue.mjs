import { spawnSync } from "node:child_process";
import { existsSync, readFileSync } from "node:fs";
import path from "node:path";
import { fileURLToPath } from "node:url";
import {
  BANNER_DARK_FILE,
  BANNER_DIR,
  BANNER_LIGHT_FILE,
  bannerContentHash,
  generateContributorBanners,
} from "./contributorsBanner.mjs";
import { buildLocalPreview } from "./contributorsIssuePreview.mjs";
import {
  chunkMentions,
  diffShowcaseSections,
  MAX_MENTIONS_PER_COMMENT,
  parseShowcaseMarker,
  renderShowcaseBody,
  renderWelcomeComment,
  selectNewMentions,
  SHOWCASE_BODY_VERSION,
  SHOWCASE_LABEL,
  SHOWCASE_TITLE,
} from "./contributorsIssueRender.mjs";
import {
  CONTRIBUTOR_REPOS,
  fetchRepoContributors,
  isHumanContributor,
  PLUGIN_COAUTHORS_PATH,
  readPluginCoauthors,
} from "../readme/contributors.mjs";

const here = path.dirname(fileURLToPath(import.meta.url));
const ROOT = path.resolve(here, "..", "..");
const REPO = "TixXin/fuyu";
const NOTES_PATH = path.join(here, "contributors-notes.json");
const DATA_DIR = path.join(ROOT, "src", "desktop", "ui", "features", "updater", "contributors", "data");
const DATASET_PATH = path.join(DATA_DIR, "contributors.json");
const AVATARS_DIR = path.join(DATA_DIR, "avatars");

export function parseIssueArgs(argv = []) {
  let previewDir = "";
  let dryRun = false;
  let apply = false;
  let create = false;
  let help = false;
  for (let i = 0; i < argv.length; i += 1) {
    const arg = argv[i];
    if (arg === "--preview") {
      const next = argv[i + 1];
      if (!next || next.startsWith("--")) return { error: "--preview requires a directory path" };
      previewDir = next;
      i += 1;
    } else if (arg === "--dry-run") {
      dryRun = true;
    } else if (arg === "--apply") {
      apply = true;
    } else if (arg === "--create") {
      create = true;
    } else if (arg === "-h" || arg === "--help") {
      help = true;
    } else {
      return { error: `Unknown argument: ${arg}` };
    }
  }
  if (apply && dryRun) return { error: "--apply and --dry-run cannot be used together" };
  if (create && !apply) return { error: "--create only works together with --apply" };
  if (!previewDir && !dryRun && !apply && !help) dryRun = true;
  return { previewDir, dryRun, apply, create, help };
}

export function issueUsage() {
  return [
    "Usage: pnpm contributors:issue [--preview <dir>] [--dry-run] [--apply]",
    "",
    "  --preview <dir>  Render GFM preview HTML + local banners into <dir>",
    "  --dry-run        Print planned section updates and @-mention batches without touching GitHub",
    "  --apply          Update the existing showcase issue and post welcome comments; never creates one",
    "  --create         With --apply: create, pin and lock the issue when it does not exist yet (first launch, run by hand)",
  ].join("\n");
}

function runGh(args, { spawn = spawnSync, input } = {}) {
  const res = spawn("gh", args, {
    encoding: "utf8",
    input,
    maxBuffer: 25 * 1024 * 1024,
  });
  if (res.error) throw res.error;
  return {
    ok: res.status === 0,
    status: res.status ?? 1,
    stdout: res.stdout || "",
    stderr: res.stderr || "",
  };
}

function fetchRepoContributorsViaGh(repo, spawn = spawnSync) {
  const res = runGh(["api", `repos/${repo}/contributors?per_page=100`, "--paginate", "--slurp"], { spawn });
  if (!res.ok) return null;
  const parsed = JSON.parse(res.stdout || "[]");
  if (!Array.isArray(parsed)) return [];
  return parsed.flatMap((page) => (Array.isArray(page) ? page : []));
}

export async function fetchPluginRepoContributors({
  repos = CONTRIBUTOR_REPOS.slice(1),
  token = process.env.GH_TOKEN || process.env.GITHUB_TOKEN || "",
  fetchImpl = fetch,
  spawn = spawnSync,
  fallbackPath = PLUGIN_COAUTHORS_PATH,
  warn = console.warn,
} = {}) {
  const merged = new Map();
  let fetchedAny = false;
  for (const repo of repos) {
    try {
      let items = null;
      if (!token) {
        items = fetchRepoContributorsViaGh(repo, spawn);
      }
      if (!items) {
        items = await fetchRepoContributors(repo, { token, fetchImpl });
      }
      fetchedAny = true;
      for (const item of items) {
        if (!isHumanContributor(item)) continue;
        const login = item.login.trim();
        const key = login.toLowerCase();
        const prev = merged.get(key);
        const count = Number(item.contributions) || 0;
        if (prev) {
          prev.contributions += count;
          if (!prev.repos.includes(repo)) prev.repos.push(repo);
        } else {
          merged.set(key, { login, contributions: count, type: item.type || "User", repo, repos: [repo] });
        }
      }
    } catch (err) {
      warn(`[contributors:issue] warning: failed to fetch ${repo} contributors (${err instanceof Error ? err.message : err})`);
    }
  }
  if (!fetchedAny && existsSync(fallbackPath)) {
    try {
      for (const entry of readPluginCoauthors(fallbackPath)) {
        if (!entry?.login) continue;
        const login = String(entry.login).trim();
        const key = login.toLowerCase();
        if (!merged.has(key)) {
          merged.set(key, { login, contributions: 1, type: "User", repo: repos[0] || "TixXin/fuyu-plugins", repos: repos.slice(0, 1) });
        }
      }
    } catch {}
  }
  return [...merged.values()].sort((a, b) => b.contributions - a.contributions || a.login.toLowerCase().localeCompare(b.login.toLowerCase()));
}

function findShowcaseIssue({ repo = REPO, label = SHOWCASE_LABEL, spawn = spawnSync, warn = console.warn } = {}) {
  const res = runGh([
    "api",
    `repos/${repo}/issues?labels=${encodeURIComponent(label)}&state=open&per_page=10`,
  ], { spawn });
  if (!res.ok) {
    warn(`[contributors:issue] warning: could not query existing showcase issue (${res.stderr.trim() || res.status})`);
    return null;
  }
  try {
    const list = JSON.parse(res.stdout || "[]");
    if (!Array.isArray(list)) return null;
    const match = list.find((item) => item && !item.pull_request);
    if (!match) return null;
    return { number: match.number, nodeId: match.node_id, title: match.title, body: match.body || "", url: match.html_url || "" };
  } catch {
    return null;
  }
}

function loadBannerHash({ dataset, avatarsDir, bannerDir, pluginContributors }) {
  const darkPath = path.join(bannerDir, BANNER_DARK_FILE);
  const lightPath = path.join(bannerDir, BANNER_LIGHT_FILE);
  if (existsSync(darkPath) && existsSync(lightPath)) {
    return bannerContentHash(readFileSync(darkPath, "utf8"), readFileSync(lightPath, "utf8"));
  }
  const generated = generateContributorBanners({ dataset, avatarsDir, outDir: bannerDir, pluginContributors, dryRun: true });
  return generated.hash;
}

function ensureLabelExists({ repo = REPO, label = SHOWCASE_LABEL, spawn = spawnSync }) {
  const check = runGh(["api", `repos/${repo}/labels/${encodeURIComponent(label)}`], { spawn });
  if (check.ok) return;
  runGh([
    "api",
    "-X",
    "POST",
    `repos/${repo}/labels`,
    "-f",
    `name=${label}`,
    "-f",
    "color=0ea5e9",
    "-f",
    "description=Pinned contributors showcase issue (auto-updated)",
  ], { spawn });
}

function applyShowcaseIssue({
  repo = REPO,
  existingIssue,
  bodyForCreate,
  renderWithMentioned,
  batches,
  initialMentioned,
  spawn = spawnSync,
  log = console.log,
}) {
  let issue = existingIssue;
  if (!issue) {
    ensureLabelExists({ repo, spawn });
    const created = runGh([
      "api",
      "-X",
      "POST",
      `repos/${repo}/issues`,
      "-f",
      `title=${SHOWCASE_TITLE}`,
      "-f",
      `body=${bodyForCreate}`,
      "-f",
      `labels[]=${SHOWCASE_LABEL}`,
    ], { spawn });
    if (!created.ok) {
      throw new Error(`Failed to create showcase issue: ${created.stderr.trim()}`);
    }
    const parsed = JSON.parse(created.stdout);
    issue = { number: parsed.number, nodeId: parsed.node_id, body: bodyForCreate, url: parsed.html_url };
    log(`[contributors:issue] created issue #${issue.number}: ${issue.url}`);

    const pinRes = runGh([
      "api",
      "graphql",
      "-f",
      "query=mutation($id:ID!){ pinIssue(input:{issueId:$id}){ issue{ number } } }",
      "-f",
      `id=${issue.nodeId}`,
    ], { spawn });
    log(pinRes.ok ? `[contributors:issue] pinned issue #${issue.number}` : `[contributors:issue] warning: pinIssue failed: ${pinRes.stderr.trim()}`);

    const lockRes = runGh(["api", "-X", "PUT", `repos/${repo}/issues/${issue.number}/lock`], { spawn });
    log(lockRes.ok ? `[contributors:issue] locked issue #${issue.number}` : `[contributors:issue] warning: lock failed: ${lockRes.stderr.trim()}`);
  }

  const mentionedNow = [...initialMentioned];
  for (let i = 0; i < batches.length; i += 1) {
    const commentBody = renderWelcomeComment(batches[i], { batchIndex: i, totalBatches: batches.length });
    const posted = runGh([
      "api",
      "-X",
      "POST",
      `repos/${repo}/issues/${issue.number}/comments`,
      "-f",
      `body=${commentBody}`,
    ], { spawn });
    if (!posted.ok) {
      const partialBody = renderWithMentioned(mentionedNow);
      if (partialBody !== issue.body) {
        runGh(["api", "-X", "PATCH", `repos/${repo}/issues/${issue.number}`, "-f", `body=${partialBody}`], { spawn });
      }
      throw new Error(`Failed to post welcome comment batch ${i + 1}/${batches.length}: ${posted.stderr.trim()}`);
    }
    for (const entry of batches[i]) mentionedNow.push(entry.login);
    log(`[contributors:issue] posted welcome comment ${i + 1}/${batches.length} (${batches[i].length} user(s))`);
  }

  const finalBody = renderWithMentioned(mentionedNow);
  if (finalBody !== issue.body) {
    const updated = runGh(["api", "-X", "PATCH", `repos/${repo}/issues/${issue.number}`, "-f", `body=${finalBody}`], { spawn });
    if (!updated.ok) throw new Error(`Failed to update issue #${issue.number}: ${updated.stderr.trim()}`);
    log(`[contributors:issue] updated issue #${issue.number} body`);
  } else {
    log(`[contributors:issue] issue #${issue.number} body unchanged`);
  }
  return { issue, mentionedCount: mentionedNow.length };
}

export async function runContributorsIssue(options = {}, deps = {}) {
  const { previewDir = "", dryRun = false, apply = false, create = false } = options;
  const {
    datasetPath = DATASET_PATH,
    notesPath = NOTES_PATH,
    bannerDir = BANNER_DIR,
    avatarsDir = AVATARS_DIR,
    repo = REPO,
    spawn = spawnSync,
    fetchPlugins = fetchPluginRepoContributors,
    log = console.log,
    warn = console.warn,
  } = deps;

  const dataset = JSON.parse(readFileSync(datasetPath, "utf8"));
  const notes = JSON.parse(readFileSync(notesPath, "utf8"));
  const pluginContributors = await fetchPlugins({ warn });
  const bannerHash = loadBannerHash({ dataset, avatarsDir, bannerDir, pluginContributors });

  const existingIssue = (dryRun || apply) ? findShowcaseIssue({ repo, spawn, warn }) : null;
  const marker = parseShowcaseMarker(existingIssue?.body || "");
  const { newcomers, skipped } = selectNewMentions({
    dataset,
    pluginContributors,
    notes,
    mentionedLogins: marker.mentioned,
  });
  const batches = chunkMentions(newcomers, MAX_MENTIONS_PER_COMMENT);
  const welcomeComments = batches.map((batch, idx) => renderWelcomeComment(batch, { batchIndex: idx, totalBatches: batches.length }));

  const renderWithMentioned = (mentioned) => renderShowcaseBody({
    dataset,
    pluginContributors,
    notes,
    markerState: { mentioned, bodyVersion: SHOWCASE_BODY_VERSION },
    bannerHash,
  });

  const plannedBody = renderWithMentioned([...marker.mentioned, ...newcomers.map((n) => n.login)]);

  if (previewDir) {
    const preview = buildLocalPreview({
      bodyMarkdown: plannedBody,
      welcomeComments,
      previewDir,
      bannerDir,
      avatarsDir,
      repo,
      spawn,
    });
    log(`[contributors:issue] preview written -> ${preview.htmlPath}`);
  }

  if (dryRun) {
    log(`[contributors:issue] dry-run summary:`);
    if (existingIssue) {
      log(`  target issue: #${existingIssue.number} (${existingIssue.url})`);
      const changedSections = diffShowcaseSections(existingIssue.body, plannedBody);
      log(`  body sections to update (${changedSections.length}): ${changedSections.length > 0 ? changedSections.join(", ") : "none"}`);
    } else {
      log(`  target issue: none found with label "${SHOWCASE_LABEL}" (would create, pin and lock)`);
      const sections = diffShowcaseSections("", plannedBody);
      log(`  body sections (${sections.length}): ${sections.join(", ")}`);
    }
    log(`  banner hash: ${bannerHash}`);
    log(`  plugin repo contributors: ${pluginContributors.length} (${pluginContributors.map((c) => c.login).join(", ") || "none"})`);
    log(`  excluded from @: maintainers=${skipped.maintainer.join(",") || "-"}, bots=${skipped.bot.join(",") || "-"}, excluded=${skipped.excluded.join(",") || "-"}, noMention=${skipped.noMention.join(",") || "-"}, alreadyMentioned=${skipped.alreadyMentioned.length}`);
    log(`  new @ mentions: ${newcomers.length} user(s) in ${batches.length} comment batch(es) (max ${MAX_MENTIONS_PER_COMMENT}/comment)`);
    for (let i = 0; i < batches.length; i += 1) {
      log(`    batch ${i + 1}/${batches.length} (${batches[i].length}): ${batches[i].map((u) => `@${u.login}`).join(", ")}`);
    }
    return { ok: true, newcomers, batches, skipped };
  }

  if (apply && !existingIssue && !create) {
    log(`[contributors:issue] no showcase issue yet; nothing created and nobody mentioned. Launch it by hand with --apply --create.`);
    return { ok: true, newcomers, batches, skipped, created: false };
  }

  if (apply) {
    applyShowcaseIssue({
      repo,
      existingIssue,
      bodyForCreate: renderWithMentioned(marker.mentioned),
      renderWithMentioned,
      batches,
      initialMentioned: marker.mentioned,
      spawn,
      log,
    });
  }

  return { ok: true, newcomers, batches, skipped };
}

async function main() {
  const parsed = parseIssueArgs(process.argv.slice(2));
  if (parsed.error) {
    console.error(`[contributors:issue] ${parsed.error}`);
    console.error(issueUsage());
    process.exitCode = 1;
    return;
  }
  if (parsed.help) {
    console.log(issueUsage());
    return;
  }
  await runContributorsIssue(parsed);
}

if (process.argv[1] && path.resolve(process.argv[1]) === fileURLToPath(import.meta.url)) {
  await main();
}
