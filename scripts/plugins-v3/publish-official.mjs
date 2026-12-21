import { spawnSync } from "node:child_process";
import { existsSync, mkdirSync, mkdtempSync, readdirSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import os from "node:os";
import path from "node:path";
import { fileURLToPath } from "node:url";

const DEFAULT_REPO_URL = "https://github.com/TixXin/fuyu";
const DEFAULT_MARKET_REPO = "TixXin/fuyu-plugins";
const DEFAULT_REF = "origin/main";
const TOOLS_PATHS = [
  "packages/plugin-cli",
  "packages/plugin-market",
  "packages/plugin-review",
  "packages/plugin-base",
];
const BRANCH_PREFIX = "publish/official-v3";
const CHECK_POLL_MS = 15_000;
const CHECK_TIMEOUT_MS = 30 * 60_000;
const NO_CHECKS_GRACE_MS = 5 * 60_000;

export function parseArgs(argv) {
  const options = {
    dryRun: false,
    yes: false,
    help: false,
    autoMerge: true,
    ref: DEFAULT_REF,
    marketRepo: DEFAULT_MARKET_REPO,
    marketDir: "",
    branch: "",
  };
  for (let i = 0; i < argv.length; i += 1) {
    const arg = argv[i];
    if (arg === "--dry-run") options.dryRun = true;
    else if (arg === "--yes" || arg === "-y") options.yes = true;
    else if (arg === "--help" || arg === "-h") options.help = true;
    else if (arg === "--no-auto-merge") options.autoMerge = false;
    else if (arg === "--ref" && argv[i + 1]) options.ref = argv[++i];
    else if (arg === "--market-repo" && argv[i + 1]) options.marketRepo = argv[++i];
    else if (arg === "--market-dir" && argv[i + 1]) options.marketDir = argv[++i];
    else if (arg === "--branch" && argv[i + 1]) options.branch = argv[++i];
    else throw new Error(`Unknown argument: ${arg}`);
  }
  if (!options.yes) options.dryRun = true;
  return options;
}

export function planOfficialPublish(localPlugins, marketSubmissions, { mainSha = "", currentToolsCommit = "", toolsChanged = false } = {}) {
  const created = [];
  const updated = [];
  const skipped = [];
  for (const plugin of [...localPlugins].sort((a, b) => a.dir.localeCompare(b.dir))) {
    if (plugin.private === true || plugin.experimental?.length) {
      skipped.push(plugin);
      continue;
    }
    const existing = marketSubmissions.get(plugin.dir);
    if (!existing) {
      created.push(plugin);
      continue;
    }
    const versions = Array.isArray(existing.versions) ? existing.versions : [];
    const alreadyListed = versions.some((entry) => entry?.version === plugin.version);
    if (!alreadyListed) {
      const previous = versions.length > 0 ? versions[versions.length - 1]?.version ?? "" : "";
      updated.push({ ...plugin, previous });
    }
  }
  const hasPluginChanges = created.length > 0 || updated.length > 0;
  const bumpTools = Boolean(hasPluginChanges && toolsChanged && mainSha && currentToolsCommit && currentToolsCommit !== mainSha);
  return {
    created,
    updated,
    skipped,
    bumpTools,
    nextToolsCommit: bumpTools ? mainSha : null,
  };
}

export function applySubmissionPlan(existingSubmission, plugin, repository = DEFAULT_REPO_URL) {
  const entry = {
    version: plugin.version,
    repository,
    commit: plugin.commit,
  };
  if (!existingSubmission) {
    return {
      name: plugin.name,
      path: plugin.path,
      versions: [entry],
    };
  }
  const versions = Array.isArray(existingSubmission.versions) ? [...existingSubmission.versions] : [];
  if (!versions.some((item) => item?.version === plugin.version)) {
    versions.push(entry);
  }
  return {
    ...existingSubmission,
    name: existingSubmission.name ?? plugin.name,
    path: existingSubmission.path ?? plugin.path,
    versions,
  };
}

export function buildPrTitleAndBody(plan, { mainSha = "" } = {}) {
  const parts = [];
  if (plan.created.length > 0) {
    parts.push(`${plan.created.length} new official plugin${plan.created.length > 1 ? "s" : ""}`);
  }
  if (plan.updated.length > 0) {
    parts.push(`${plan.updated.length} official plugin update${plan.updated.length > 1 ? "s" : ""}`);
  }
  const title = `feat(v3): publish ${parts.join(" and ")}`;
  const lines = ["## 改了什么"];
  if (plan.bumpTools && mainSha) {
    lines.push(`- 同步 \`market/v3/tools.json\` 到 \`TixXin/fuyu\` \`${mainSha.slice(0, 9)}\``);
  }
  if (plan.created.length > 0) {
    lines.push(`- 上架 ${plan.created.length} 个新官方插件：`);
    for (const item of plan.created) {
      lines.push(`  - \`${item.name}\` \`${item.version}\``);
    }
  }
  if (plan.updated.length > 0) {
    lines.push(`- 更新 ${plan.updated.length} 个已有官方插件：`);
    for (const item of plan.updated) {
      const prev = item.previous ? `${item.previous} -> ` : "";
      lines.push(`  - \`${item.name}\` \`${prev}${item.version}\``);
    }
  }
  return { title, body: lines.join("\n") };
}

export function requiredChecksVerdict(checks) {
  if (!Array.isArray(checks) || checks.length === 0) return "none";
  if (checks.some((check) => check?.bucket === "fail" || check?.bucket === "cancel")) return "fail";
  if (checks.some((check) => check?.bucket === "pending")) return "pending";
  return "pass";
}

function sleep(ms) {
  Atomics.wait(new Int32Array(new SharedArrayBuffer(4)), 0, 0, ms);
}

function prState(prUrl, options, cwd) {
  return run("gh", ["pr", "view", prUrl, "--repo", options.marketRepo, "--json", "state", "--jq", ".state"], { cwd, allowFailure: true }).stdout;
}

function waitForRequiredChecks(prUrl, options, cwd) {
  const started = Date.now();
  let last = "";
  while (Date.now() - started < CHECK_TIMEOUT_MS) {
    if (prState(prUrl, options, cwd) === "MERGED") return "merged";
    const res = run("gh", ["pr", "checks", prUrl, "--repo", options.marketRepo, "--required", "--json", "name,bucket"], { cwd, allowFailure: true });
    let checks = [];
    try {
      checks = res.stdout ? JSON.parse(res.stdout) : [];
    } catch {
      checks = [];
    }
    const verdict = requiredChecksVerdict(checks);
    if (verdict === "pass" || verdict === "fail") return verdict;
    if (verdict === "none" && Date.now() - started > NO_CHECKS_GRACE_MS) return "none";
    if (verdict !== last) console.log(`Waiting for the required checks on ${prUrl} (${verdict})...`);
    last = verdict;
    sleep(CHECK_POLL_MS);
  }
  return "timeout";
}

function mergeWhenChecksPass(prUrl, options, cwd) {
  const verdict = waitForRequiredChecks(prUrl, options, cwd);
  if (verdict === "merged") {
    console.log(`Auto-merge merged ${prUrl}; Publish v3 will sign and update index.v3.json.`);
    return;
  }
  if (verdict !== "pass") {
    const reason = { fail: "failed", none: "never reported", timeout: "did not finish in 30 minutes" }[verdict];
    console.log(`The required checks ${reason}. Fix the PR and re-run this script, or merge it by hand: ${prUrl}`);
    process.exitCode = 1;
    return;
  }
  const merged = run("gh", ["pr", "merge", prUrl, "--repo", options.marketRepo, "--merge", "--delete-branch"], { cwd, allowFailure: true });
  if (merged.status === 0 || prState(prUrl, options, cwd) === "MERGED") {
    console.log(`Merged ${prUrl}; Publish v3 will sign and update index.v3.json.`);
    return;
  }
  console.log(`Could not merge (${merged.stderr || "unknown error"}). Please merge it at: ${prUrl}`);
  process.exitCode = 1;
}

function run(command, args, { cwd, allowFailure = false } = {}) {
  const res = spawnSync(command, args, { cwd, encoding: "utf8" });
  if (res.error) throw res.error;
  if (res.status !== 0 && !allowFailure) {
    const detail = (res.stderr || res.stdout || "").trim();
    throw new Error(`${command} ${args.join(" ")} failed (${res.status}): ${detail}`);
  }
  return { status: res.status ?? 0, stdout: (res.stdout ?? "").trim(), stderr: (res.stderr ?? "").trim() };
}

function collectLocalOfficialPlugins(repoRoot, ref) {
  const tree = run("git", ["ls-tree", "-r", "--name-only", ref, "--", "plugins/v3/official"], { cwd: repoRoot }).stdout;
  const pkgPaths = tree
    .split(/\r?\n/)
    .map((line) => line.trim())
    .filter((line) => /^plugins\/v3\/official\/[^/]+\/package\.json$/.test(line));
  const plugins = [];
  for (const pkgPath of pkgPaths) {
    const dir = pkgPath.split("/")[3];
    const relDir = `plugins/v3/official/${dir}`;
    const commit = run("git", ["log", "-n", "1", "--format=%H", ref, "--", relDir], { cwd: repoRoot }).stdout;
    if (!commit) continue;
    const rawPkg = run("git", ["show", `${commit}:${pkgPath}`], { cwd: repoRoot }).stdout;
    const pkg = JSON.parse(rawPkg);
    if (!pkg.name || !pkg.version) continue;
    plugins.push(officialPluginOf(pkg, { dir, commit, path: relDir }));
  }
  return plugins;
}

export function officialPluginOf(pkg, { dir, commit, path: relDir }) {
  return {
    dir,
    name: pkg.name,
    version: pkg.version,
    commit,
    path: relDir,
    private: pkg.private === true,
    experimental: Array.isArray(pkg.fuyu?.experimental) ? pkg.fuyu.experimental : [],
  };
}

function skipReason(item) {
  return item.private ? "private in package.json, not ready for the market" : `fuyu.experimental (${item.experimental.join(", ")}), the market rejects experimental slots`;
}

function detectToolsChanged(repoRoot, currentToolsCommit, ref) {
  if (!currentToolsCommit) return false;
  const hasCommit = run("git", ["cat-file", "-e", `${currentToolsCommit}^{commit}`], { cwd: repoRoot, allowFailure: true });
  if (hasCommit.status !== 0) return false;
  const diff = run("git", ["diff", "--name-only", `${currentToolsCommit}..${ref}`, "--", ...TOOLS_PATHS], { cwd: repoRoot }).stdout;
  return diff.length > 0;
}

function loadMarketSubmissions(marketDir) {
  const subDir = path.join(marketDir, "plugins", "v3", "fuyu");
  const map = new Map();
  if (!existsSync(subDir)) return map;
  for (const name of readdirSync(subDir)) {
    if (!name.endsWith(".json")) continue;
    const dir = name.slice(0, -".json".length);
    const parsed = JSON.parse(readFileSync(path.join(subDir, name), "utf8"));
    map.set(dir, parsed);
  }
  return map;
}

function printUsage() {
  console.log("Usage: pnpm plugin:publish-official [--dry-run] [--yes] [--ref origin/main] [--market-repo TixXin/fuyu-plugins] [--no-auto-merge]");
}

function main() {
  const options = parseArgs(process.argv.slice(2));
  if (options.help) {
    printUsage();
    return;
  }
  const scriptDir = path.dirname(fileURLToPath(import.meta.url));
  const repoRoot = path.resolve(scriptDir, "..", "..");
  if (options.ref === DEFAULT_REF) {
    run("git", ["fetch", "origin", "main"], { cwd: repoRoot });
  }
  const mainSha = run("git", ["rev-parse", options.ref], { cwd: repoRoot }).stdout;
  const localPlugins = collectLocalOfficialPlugins(repoRoot, options.ref);
  const siblingMarket = options.marketDir || path.resolve(repoRoot, "..", "fuyu-plugins");
  const tempRoot = mkdtempSync(path.join(os.tmpdir(), "fuyu-official-publish-"));
  const cloneDir = path.join(tempRoot, "fuyu-plugins");

  try {
    const cloneArgs = ["clone", "--depth", "1", "--branch", "main"];
    if (existsSync(path.join(siblingMarket, ".git"))) {
      cloneArgs.push("--reference", siblingMarket);
    }
    cloneArgs.push(`https://github.com/${options.marketRepo}.git`, cloneDir);
    run("git", cloneArgs, { cwd: tempRoot });

    const toolsPath = path.join(cloneDir, "market", "v3", "tools.json");
    const toolsDoc = existsSync(toolsPath) ? JSON.parse(readFileSync(toolsPath, "utf8")) : {};
    const currentToolsCommit = toolsDoc.commit ?? "";
    const toolsChanged = detectToolsChanged(repoRoot, currentToolsCommit, options.ref);
    const marketSubmissions = loadMarketSubmissions(cloneDir);
    const plan = planOfficialPublish(localPlugins, marketSubmissions, {
      mainSha,
      currentToolsCommit,
      toolsChanged,
    });

    for (const item of plan.skipped) {
      console.log(`  - [skip]   ${item.name}@${item.version}: ${skipReason(item)}`);
    }
    if (plan.created.length === 0 && plan.updated.length === 0) {
      console.log(`All ${localPlugins.length} official v3 plugins are up to date in ${options.marketRepo}.`);
      return;
    }

    console.log(`Pending official v3 plugin releases against ${options.marketRepo} (${options.ref} @ ${mainSha.slice(0, 9)}):`);
    for (const item of plan.created) {
      console.log(`  + [new]    ${item.name}@${item.version} (${item.commit.slice(0, 9)})`);
    }
    for (const item of plan.updated) {
      console.log(`  ^ [update] ${item.name}@${item.previous || "?"} -> ${item.version} (${item.commit.slice(0, 9)})`);
    }
    if (plan.bumpTools) {
      console.log(`  * [tools]  market/v3/tools.json ${currentToolsCommit.slice(0, 9)} -> ${mainSha.slice(0, 9)}`);
    }

    if (options.dryRun) {
      console.log("\nDry run only. Re-run with --yes to open the publish PR in " + options.marketRepo + ".");
      return;
    }

    const openPrsRaw = run("gh", ["pr", "list", "--repo", options.marketRepo, "--state", "open", "--json", "number,url,headRefName,title"], { cwd: cloneDir }).stdout;
    const openPrs = openPrsRaw ? JSON.parse(openPrsRaw) : [];
    const existingPr = openPrs.find((pr) => typeof pr.headRefName === "string" && pr.headRefName.startsWith(BRANCH_PREFIX));
    if (existingPr) {
      console.log(`An official publish PR is already open: #${existingPr.number} ${existingPr.url} (${existingPr.headRefName})`);
      if (options.autoMerge) mergeWhenChecksPass(existingPr.url, options, cloneDir);
      return;
    }

    const stamp = new Date().toISOString().slice(0, 10);
    const branch = options.branch || `${BRANCH_PREFIX}-${stamp}-${mainSha.slice(0, 7)}`;
    run("git", ["checkout", "-b", branch], { cwd: cloneDir });

    if (plan.bumpTools) {
      toolsDoc.commit = plan.nextToolsCommit;
      writeFileSync(toolsPath, JSON.stringify(toolsDoc, null, 2) + "\n", "utf8");
    }

    const subDir = path.join(cloneDir, "plugins", "v3", "fuyu");
    mkdirSync(subDir, { recursive: true });
    for (const item of [...plan.created, ...plan.updated]) {
      const targetPath = path.join(subDir, `${item.dir}.json`);
      const nextDoc = applySubmissionPlan(marketSubmissions.get(item.dir), item, DEFAULT_REPO_URL);
      writeFileSync(targetPath, JSON.stringify(nextDoc, null, 2) + "\n", "utf8");
    }

    const { title, body } = buildPrTitleAndBody(plan, { mainSha });
    run("git", ["add", "market/v3/tools.json", "plugins/v3/fuyu"], { cwd: cloneDir });
    run("git", ["commit", "-m", title], { cwd: cloneDir });
    run("git", ["push", "-u", "origin", branch], { cwd: cloneDir });

    const prUrl = run("gh", ["pr", "create", "--repo", options.marketRepo, "--base", "main", "--head", branch, "--title", title, "--body", body], { cwd: cloneDir }).stdout;
    console.log(`Opened publish PR: ${prUrl}`);

    if (options.autoMerge) {
      const merged = run("gh", ["pr", "merge", prUrl, "--repo", options.marketRepo, "--auto", "--merge", "--delete-branch"], { cwd: cloneDir, allowFailure: true });
      if (merged.status !== 0) {
        console.log(`Could not enable auto-merge (${merged.stderr || "permission denied"}); merging directly once the required checks pass.`);
      }
      mergeWhenChecksPass(prUrl, options, cloneDir);
    }
  } finally {
    rmSync(tempRoot, { recursive: true, force: true });
  }
}

const isEntry = process.argv[1] && path.resolve(process.argv[1]) === fileURLToPath(import.meta.url);
if (isEntry) {
  main();
}
