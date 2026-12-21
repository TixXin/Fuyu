import { spawnSync } from "node:child_process";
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

export function caskForRelease(tag, { run, repo = RELEASE_REPO }) {
  const view = run("gh", ["release", "view", tag, "--repo", repo, "--json", "tagName,assets"], { capture: true, allowFailure: true });
  if (view.status !== 0) throw new Error(`gh release view ${tag} failed: ${(view.stderr || view.stdout || "").trim()}`);
  const metadata = resolveCaskMetadata({ releaseJson: JSON.parse(view.stdout), repo });
  return { metadata, content: renderCask(metadata) };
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
  return "updated";
}

export function updateHomebrewTap({ run, notify, version, tag, prerelease, withMac }, { clock = releaseClock, log = console.log, error = console.error } = {}) {
  const skip = homebrewSkipReason({ prerelease, withMac });
  if (skip) {
    log(`Homebrew tap left alone: ${skip}.`);
    clock.mark("homebrew");
    return "skipped";
  }
  try {
    const { content } = caskForRelease(tag, { run });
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
