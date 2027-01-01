import { spawnSync } from "node:child_process";
import { existsSync, mkdirSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { dirname, join } from "node:path";
import { pathToFileURL } from "node:url";
import { mainCheckout, PUBLISH_DIR, targetDir } from "../build/build-dirs.mjs";
import { ciRunTitle } from "./ci-artifact.mjs";
import { findCiRun } from "./ci-build.mjs";
import { MAC_WORKFLOW, startIntelBuild, startMacBuild } from "./mac-build.mjs";
import { keepPrefetched, startPrefetch } from "./prefetch.mjs";
import { readVersion, VERSION_FILES } from "./versions.mjs";
import { startWindowsBuild, WINDOWS_WORKFLOW } from "./windows-build.mjs";

const REPO = "TixXin/fuyu";
export const PREBUILD_FILE = join(targetDir(mainCheckout(), PUBLISH_DIR), "prebuild.json");

const LABELS = { windows: "Windows", mac: "macOS" };

const SHIPPED_DOCS = ["docs/releases/", "docs/assets/logo/"];
export const OUTSIDE_INSTALLER = ["docs/", "tests/", ".claude/", "src/fuyu/"];

export function shipsInInstaller(path) {
  const clean = path.replaceAll("\\", "/");
  return SHIPPED_DOCS.some((prefix) => clean.startsWith(prefix)) || !OUTSIDE_INSTALLER.some((prefix) => clean.startsWith(prefix));
}

export function changedFiles(run, from) {
  const diff = run("git", ["-c", "core.quotePath=false", "diff", "--name-only", "--no-renames", from, "HEAD"], { capture: true, allowFailure: true });
  return diff.status === 0 ? diff.stdout.split("\n").map((line) => line.trim()).filter(Boolean) : null;
}

export function matchingPrebuild(record, { version, tree, changed = null }) {
  if (!record || record.version !== version) return null;
  if (record.tree !== tree && !(Array.isArray(changed) && changed.every((path) => !shipsInInstaller(path)))) return null;
  return Number.isInteger(record.windows) || Number.isInteger(record.mac) ? record : null;
}

export function reusedRuns(record, wanted, repo) {
  const reused = { lines: [] };
  for (const platform of ["windows", "mac"]) {
    const runId = record?.[platform];
    if (!wanted[platform] || !Number.isInteger(runId)) continue;
    reused[platform] = { runId };
    const url = `https://github.com/${repo}/actions/runs/${runId}`;
    reused.lines.push(record.built?.includes(platform)
      ? `Reusing the ${LABELS[platform]} build that already succeeded for v${record.version} with these files, instead of building it again: ${url}`
      : `Using the ${LABELS[platform]} prebuild started at ${record.revision.slice(0, 8)}: ${url}`);
  }
  if (reused.lines.length > 0) reused.lines.push("  (pass --no-prebuild to build again)");
  return reused;
}

export function readPrebuild(file = PREBUILD_FILE) {
  try {
    return existsSync(file) ? JSON.parse(readFileSync(file, "utf8")) : null;
  } catch {
    return null;
  }
}

function writeRecord(record, file) {
  mkdirSync(dirname(file), { recursive: true });
  writeFileSync(file, `${JSON.stringify(record, null, 2)}\n`);
}

export function rememberBuild(record, platform, runId, { version, revision = null, dir = null, file = PREBUILD_FILE, root } = {}) {
  const next = { ...record, [platform]: runId, built: [...new Set([...(record.built ?? []), platform])] };
  if (revision && revision !== record.revision) next.revisions = { ...record.revisions, [platform]: revision };
  writeRecord(next, file);
  if (dir) keepPrefetched(platform, { record: next, version, src: dir, root });
  return next;
}

export function dropRun(record, platform, { file = PREBUILD_FILE } = {}) {
  const next = { ...record, built: (record.built ?? []).filter((kept) => kept !== platform) };
  delete next[platform];
  writeRecord(next, file);
  return next;
}

export function forgetPrebuild(file = PREBUILD_FILE) {
  rmSync(file, { force: true });
}

function git(args) {
  const result = spawnSync("git", args, { encoding: "utf8", windowsHide: true });
  if (result.status !== 0) throw new Error(`git ${args.join(" ")} failed: ${result.stderr.trim()}`);
  return result.stdout.trim();
}

function gh(command, args, options = {}) {
  const result = spawnSync(command, args, { encoding: "utf8", windowsHide: true, stdio: options.capture ? "pipe" : "inherit" });
  return { status: result.status, stdout: result.stdout ?? "", stderr: result.stderr ?? "" };
}

function prebuild({ download }) {
  const versions = Object.entries(VERSION_FILES).map(([kind, path]) => readVersion(kind, readFileSync(path, "utf8")));
  const version = versions[0];
  if (!version || versions.some((found) => found !== version)) throw new Error("The four version files disagree; run pnpm release:version first.");
  const revision = git(["rev-parse", "HEAD"]);
  if (!git(["branch", "-r", "--contains", revision]).includes("origin/")) {
    throw new Error(`${revision} is not on GitHub yet: run pnpm mq:land --yes first, then this.`);
  }
  const tree = git(["rev-parse", "HEAD^{tree}"]);
  const record = { version, revision, tree, at: new Date().toISOString() };
  for (const [key, start, workflow] of [["windows", startWindowsBuild, WINDOWS_WORKFLOW], ["mac", startMacBuild, MAC_WORKFLOW]]) {
    const started = start(gh, { repo: REPO, revision, version });
    if (started.problem) throw new Error(started.problem);
    const found = findCiRun(gh, { workflow, repo: REPO, since: started.since, title: ciRunTitle(workflow, version, revision) });
    if (!found) throw new Error(`${workflow} was started but its run did not show up within a minute`);
    record[key] = found.databaseId;
    console.log(`✓ ${workflow}: ${found.url}`);
  }
  const intel = startIntelBuild(gh, { repo: REPO, revision, version });
  console.log(intel.problem ? `! The Intel Mac build did not start; pnpm release starts it again: ${intel.problem}` : "✓ release-macos.yml for Intel Macs");
  mkdirSync(dirname(PREBUILD_FILE), { recursive: true });
  writeFileSync(PREBUILD_FILE, `${JSON.stringify(record, null, 2)}\n`);
  console.log(`\n✓ Prebuilding v${version} at ${revision.slice(0, 8)}. Once the PR is merged, pnpm release uses these runs if main has the same files.`);
  if (download) {
    const log = startPrefetch(record);
    console.log(`✓ A background process downloads and signs both builds as soon as they finish, so pnpm release does not wait for the download (log: ${log}; --no-download turns it off).`);
  }
}

if (process.argv[1] && import.meta.url === pathToFileURL(process.argv[1]).href) {
  try {
    prebuild({ download: !process.argv.includes("--no-download") });
  } catch (error) {
    console.error(`\n✗ ${error.message}`);
    process.exit(1);
  }
}
