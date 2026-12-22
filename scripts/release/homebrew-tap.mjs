import { spawnSync } from "node:child_process";
import { existsSync, mkdtempSync, rmSync } from "node:fs";
import { tmpdir } from "node:os";
import path from "node:path";
import { fileURLToPath } from "node:url";
import { isPrerelease } from "./channel.mjs";
import { releaseClock } from "./timing.mjs";
import { renderCask, resolveCaskMetadata } from "../macos/homebrew-cask.mjs";

export const RELEASE_REPO = "TixXin/fuyu";
export const TAP_REPO = "TixXin/homebrew-fuyu";
export const TAP_CASK = "Casks/fuyu.rb";

export function homebrewSkipReason({ prerelease, withMac }) {
  if (prerelease) return "betas stay out of the Homebrew cask";
  if (!withMac) return "this release has no Mac build";
  return null;
}

export function releaseProblem(release, tag) {
  if (release?.tagName !== tag) return `the release is ${release?.tagName ?? "missing"}, not ${tag}`;
  if (release.isDraft) return `${tag} is still a draft`;
  if (release.isPrerelease) return `${tag} is a pre-release`;
  return null;
}

function withDmg(tag, { run, repo, dmg, name }, use) {
  if (dmg && existsSync(dmg)) return use(dmg);
  const dir = mkdtempSync(path.join(tmpdir(), "fuyu-cask-"));
  try {
    const got = run("gh", ["release", "download", tag, "--repo", repo, "--pattern", name, "--dir", dir], { capture: true, allowFailure: true });
    if (got.status !== 0) throw new Error(`could not download ${name} to check its SHA-256: ${(got.stderr || got.stdout || "").trim()}`);
    return use(path.join(dir, name));
  } finally {
    rmSync(dir, { recursive: true, force: true });
  }
}

export function caskForRelease(tag, { run, repo = RELEASE_REPO, version = tag.replace(/^v/, ""), dmg = null }) {
  const view = run("gh", ["release", "view", tag, "--repo", repo, "--json", "tagName,assets,isDraft,isPrerelease"], { capture: true, allowFailure: true });
  if (view.status !== 0) throw new Error(`gh release view ${tag} failed: ${(view.stderr || view.stdout || "").trim()}`);
  const release = JSON.parse(view.stdout);
  const problem = releaseProblem(release, tag);
  if (problem) throw new Error(problem);
  const name = `Fuyu_${version}_aarch64.dmg`;
  const metadata = withDmg(tag, { run, repo, dmg, name }, (dmgPath) => resolveCaskMetadata({ releaseJson: release, repo, version, dmgPath }));
  return { metadata, content: renderCask(metadata) };
}

export function tapCommitProblem(commit, caskPath = TAP_CASK) {
  const files = (commit?.files ?? []).map((file) => file.filename);
  if (files.length !== 1 || files[0] !== caskPath) return `it changed ${files.join(", ") || "no files"}, not only ${caskPath}`;
  return null;
}

export function pushCask(content, { run, version, tapRepo = TAP_REPO, caskPath = TAP_CASK }) {
  const endpoint = `repos/${tapRepo}/contents/${caskPath}`;
  const current = run("gh", ["api", endpoint], { capture: true, allowFailure: true });
  let sha = null;
  if (current.status === 0) {
    const body = JSON.parse(current.stdout);
    if (Buffer.from(body.content ?? "", "base64").toString("utf8") === content) return "unchanged";
    sha = body.sha;
  }
  const put = run("gh", [
    "api", "-X", "PUT", endpoint,
    "-f", `message=fuyu ${version}`,
    "-f", `content=${Buffer.from(content, "utf8").toString("base64")}`,
    ...(sha ? ["-f", `sha=${sha}`] : []),
  ], { capture: true, allowFailure: true });
  if (put.status !== 0) throw new Error(`could not write ${tapRepo}/${caskPath}: ${(put.stderr || put.stdout || "").trim()}`);
  const commitSha = JSON.parse(put.stdout || "{}").commit?.sha;
  const commit = commitSha ? run("gh", ["api", `repos/${tapRepo}/commits/${commitSha}`], { capture: true, allowFailure: true }) : null;
  const problem = commit?.status === 0 ? tapCommitProblem(JSON.parse(commit.stdout), caskPath) : "GitHub did not say which commit it made";
  if (problem) throw new Error(`the tap commit ${commitSha ?? ""} needs a look: ${problem}`);
  return "updated";
}

export function updateHomebrewTap({ run, notify, version, tag, prerelease, withMac, dmg = null }, { clock = releaseClock, log = console.log, error = console.error } = {}) {
  const skip = homebrewSkipReason({ prerelease, withMac });
  if (skip) {
    log(`Homebrew tap left alone: ${skip}.`);
    clock.mark("homebrew");
    return "skipped";
  }
  try {
    const { content } = caskForRelease(tag, { run, version, dmg });
    const outcome = pushCask(content, { run, version });
    clock.done("homebrew", outcome === "unchanged" ? `Homebrew tap ${TAP_REPO} already offers ${tag}.` : `Homebrew tap ${TAP_REPO} now offers ${tag}.`);
    return outcome;
  } catch (failure) {
    const retry = `node scripts/release/homebrew-tap.mjs ${tag}`;
    error(`  Could not update the Homebrew tap for ${tag} (${failure.message}); run ${retry}.`);
    notify?.problem(`The Homebrew tap still offers the previous version; run ${retry}.`);
    clock.mark("homebrew");
    return "failed";
  }
}

function runCommand(command, args, options = {}) {
  return spawnSync(command, args, { encoding: "utf8", stdio: options.capture ? "pipe" : "inherit", shell: process.platform === "win32" });
}

if (process.argv[1] && path.resolve(process.argv[1]) === fileURLToPath(import.meta.url)) {
  const raw = process.argv[2];
  if (!raw || raw.startsWith("-")) {
    console.error("Usage: node scripts/release/homebrew-tap.mjs v<version>   (final releases with a Mac build only)");
    process.exit(raw === "-h" || raw === "--help" ? 0 : 1);
  }
  const tag = raw.startsWith("v") ? raw : `v${raw}`;
  const version = tag.slice(1);
  const outcome = updateHomebrewTap({ run: runCommand, version, tag, prerelease: isPrerelease(version), withMac: true });
  if (outcome === "failed" || outcome === "skipped") process.exit(1);
}
