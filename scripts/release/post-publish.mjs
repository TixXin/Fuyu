import { mkdirSync, readFileSync, writeFileSync } from "node:fs";
import { join } from "node:path";
import { finishedIssues, readTasks, shippedIssues, tellIssues, channelProblems, darwinProblems } from "./after-release.mjs";
import { BETA_CHANNEL_TAG, shouldUpdateBetaManifest } from "./channel.mjs";
import { baseTag } from "./notes-draft.mjs";
import { releaseClock } from "./timing.mjs";
import { EXE_NAME, installExe } from "../build/build-exe.mjs";
import { mainCheckout, PUBLISH_DIR, targetDir } from "../build/build-dirs.mjs";

const RELEASE_DIR = join(targetDir(mainCheckout(), PUBLISH_DIR), "release");
const BUNDLE_DIR = join(RELEASE_DIR, "bundle", "nsis");
const EXE = join(RELEASE_DIR, EXE_NAME);
const BETA_CHANNEL_DIR = join(RELEASE_DIR, "beta-channel");
const CHECK_DIR = join(RELEASE_DIR, "channel-check");
const REPO = "TixXin/fuyu";

export function renderShareImage({ run, notify, version, tag }) {
  const out = join(mainCheckout(), "src/desktop/tauri", "target", "release-share", tag);
  const push = Boolean(process.env.FUYU_BOT_INBOX || process.env.FUYU_FUXI);
  const result = run(process.execPath, [join("scripts", "release", "share-card.mjs"), version, "--out", out, ...(push ? ["--push"] : [])], { allowFailure: true });
  if (result.status !== 0) {
    const retry = `run pnpm release:share ${version} --no-open --push, leaving FUYU_BOT_INBOX or FUYU_FUXI empty for the group that already has it`;
    console.error(`  Could not render or push the share image for ${tag}; ${retry}.`);
    notify?.problem(`The ${tag} share image did not reach every group; ${retry}.`);
  } else if (!push) console.error(`\n! The share image was not pushed anywhere: neither FUYU_BOT_INBOX (QQ bot, see src/bot/README.md) nor FUYU_FUXI (WeChat through Fuxi) is set on this machine. Set one, then run pnpm release:share ${version} --push.`);
}

export function installLocally({ tag }) {
  try {
    const exe = installExe(EXE);
    releaseClock.done("install here", `This machine now runs ${tag}: ${exe}`);
  } catch (error) {
    console.error(`  Could not put ${tag}'s exe in place (${error.message}); run pnpm build:exe instead.`);
    releaseClock.mark("install here");
  }
}

export function updateBetaChannel(target, { run, version, tag }) {
  const dir = BETA_CHANNEL_DIR;
  mkdirSync(dir, { recursive: true });
  const exists = run("gh", ["release", "view", BETA_CHANNEL_TAG, "--repo", REPO], { capture: true, allowFailure: true });
  if (exists.status !== 0) {
    const notes = join(dir, "notes.md");
    writeFileSync(notes, "Update manifest of the beta channel, refreshed by every release. Do not delete.\n");
    run("gh", [
      "release", "create", BETA_CHANNEL_TAG, "--repo", REPO, "--target", target,
      "--prerelease", "--latest=false", "--title", BETA_CHANNEL_TAG, "--notes-file", notes,
    ]);
  }
  const current = run("gh", [
    "release", "download", BETA_CHANNEL_TAG, "--repo", REPO, "--pattern", "latest.json", "--dir", dir, "--clobber",
  ], { capture: true, allowFailure: true });
  const currentVersion = current.status === 0
    ? JSON.parse(readFileSync(join(dir, "latest.json"), "utf8")).version
    : null;
  if (!shouldUpdateBetaManifest(version, currentVersion)) {
    console.log(`Beta channel keeps v${currentVersion}, which is newer than ${tag}.`);
    releaseClock.mark("beta channel");
    return;
  }
  run("gh", ["release", "upload", BETA_CHANNEL_TAG, `${BUNDLE_DIR}/latest.json`, "--repo", REPO, "--clobber"]);
  releaseClock.done("beta channel", `Beta channel now offers ${tag}.`);
}

export function verifyChannels({ run, fail, version, tag, prerelease, withMac = false, withIntel = false }) {
  const read = (name, tagArgs) => {
    const dir = join(CHECK_DIR, name);
    mkdirSync(dir, { recursive: true });
    const result = run("gh", ["release", "download", ...tagArgs, "--repo", REPO, "--pattern", "latest.json", "--dir", dir, "--clobber"], { capture: true, allowFailure: true });
    return result.status === 0 ? JSON.parse(readFileSync(join(dir, "latest.json"), "utf8")) : null;
  };
  let problems = [];
  for (let attempt = 0; attempt < 4; attempt += 1) {
    if (attempt > 0) Atomics.wait(new Int32Array(new SharedArrayBuffer(4)), 0, 0, 5000);
    const manifests = { stable: read("stable", []), beta: read("beta", [BETA_CHANNEL_TAG]) };
    problems = channelProblems(version, { stable: manifests.stable?.version ?? null, beta: manifests.beta?.version ?? null });
    if (withMac) problems.push(...darwinProblems(version, manifests, { intel: withIntel }));
    if (problems.length === 0) break;
  }
  if (problems.length > 0) {
    fail(`${tag} is published, but the update channels are off:\n${problems.join("\n")}\nSee "撤回有问题的版本" in docs/features/updater.md.`);
  }
  releaseClock.done("channels", `Channels read back: stable offers ${prerelease ? "the last final release" : tag}, beta offers ${tag}.`);
}

export async function tellShippedIssues(target, { run, version, tag }) {
  run("git", ["fetch", "--quiet", "--tags", "origin"], { allowFailure: true });
  const tags = run("git", ["tag", "--list", "v*"], { capture: true }).stdout.split("\n").map((line) => line.trim()).filter(Boolean);
  const base = baseTag(version, tags);
  const log = run("git", ["log", "--no-merges", "--format=%H%x09%s", base ? `${base}..${target}` : target], { capture: true }).stdout;
  const commits = log.split("\n").filter(Boolean).map((line) => {
    const [hash, ...subject] = line.split("\t");
    return { hash, subject: subject.join("\t") };
  });
  const tasks = readTasks();
  const shipped = shippedIssues(tasks, commits);
  const url = `https://github.com/${REPO}/releases/tag/${tag}`;
  const dir = join(CHECK_DIR, "comments");
  mkdirSync(dir, { recursive: true });
  for (const line of await tellIssues(shipped, { tag, url, repo: REPO, dir, finished: finishedIssues(tasks) })) console.log(line);
  if (shipped.size === 0) console.log(`No GitHub issue has a task with a commit in ${tag}.`);
}
