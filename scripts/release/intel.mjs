import { spawnSync } from "node:child_process";
import { createHash } from "node:crypto";
import { mkdirSync, mkdtempSync, readFileSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { basename, join } from "node:path";
import { pathToFileURL } from "node:url";
import { mainCheckout } from "../build/build-dirs.mjs";
import { runShortage } from "../mq/runnerShortage.mjs";
import { BETA_CHANNEL_TAG } from "./channel.mjs";
import { commandLine } from "./command-line.mjs";
import { finishIntelBuild, macFiles, startIntelBuild } from "./mac-build.mjs";
import { intelNotes } from "./notes-draft.mjs";
import { loadSigningEnvironment } from "./release-signing.mjs";
import { signedVersionProblem } from "./signed-version.mjs";
import { sleep } from "./smoke-test.mjs";
import { addToSite } from "./site-import.mjs";

const REPO = "TixXin/fuyu";
const ARCH = "x64";
export const INTEL_KEYS = ["darwin-x86_64", "darwin-x86_64-app"];
export const intelCommand = (version) => `pnpm release:intel ${version}`;

export function withIntelEntries(manifest, { version, signature, url, notes }) {
  if (manifest.version !== version) throw new Error(`latest.json is for ${manifest.version}, not ${version}`);
  const problem = signedVersionProblem(signature, version, "the Intel Mac signature");
  if (problem) throw new Error(problem);
  const entry = { signature: signature.trim(), url };
  return { ...manifest, notes, platforms: { ...manifest.platforms, ...Object.fromEntries(INTEL_KEYS.map((key) => [key, entry])) } };
}

export function withChecksum(sums, name, digest) {
  const others = sums.split(/\r?\n/).filter((line) => line.trim() && !line.endsWith(`  ${name}`));
  return `${[...others, `${digest}  ${name}`].join("\n")}\n`;
}

const sha256 = (path) => createHash("sha256").update(readFileSync(path)).digest("hex");

export async function addIntel(run, { version, repo = REPO, site = true, publish = true, dir, wait = sleep, build = { startIntelBuild, finishIntelBuild }, toSite = addToSite, log = console.log }) {
  const tag = `v${version}`;
  const gh = (...args) => run("gh", args, { capture: true, allowFailure: true });
  const must = (what, ...args) => {
    const result = gh(...args);
    if (result.status !== 0) throw new Error(`could not ${what}: ${(result.stderr || result.stdout || "gh failed").trim()}`);
    return result.stdout;
  };
  const view = () => JSON.parse(must(`read ${tag}`, "release", "view", tag, "--repo", repo, "--json", "isDraft,body,assets"));
  const release = view();
  if (release.isDraft) throw new Error(`${tag} is still a draft`);
  const files = macFiles(dir, version, ARCH);
  const packages = [files.dmg, files.archive, files.signature];
  const names = packages.map((path) => basename(path));
  mkdirSync(dir, { recursive: true });
  const complete = names.every((name) => release.assets.some((asset) => asset.name === name));
  if (complete) {
    must("download the Intel files", "release", "download", tag, "--repo", repo, "--dir", dir, "--clobber", ...names.flatMap((name) => ["--pattern", name]));
    log(`${tag} already has the Intel Mac files; checking the update manifests.`);
  } else {
    const revision = must(`find the commit of ${tag}`, "api", `repos/${repo}/commits/${tag}`, "--jq", ".sha").trim();
    const started = build.startIntelBuild(run, { repo, revision, version });
    if (started.problem) throw new Error(started.problem);
    const problem = build.finishIntelBuild(run, { repo, version, revision, since: started.since, runId: started.runId, dir, shortage: runShortage, wait });
    if (problem) throw new Error(problem);
  }

  const before = join(dir, "before");
  mkdirSync(before, { recursive: true });
  must("download the manifests", "release", "download", tag, "--repo", repo, "--pattern", "latest.json", "--pattern", "SHA256SUMS.txt", "--dir", before, "--clobber");
  const current = view();
  const notes = intelNotes(current.body, version);
  const manifest = withIntelEntries(JSON.parse(readFileSync(join(before, "latest.json"), "utf8")), {
    version,
    signature: readFileSync(files.signature, "utf8"),
    url: `https://github.com/${repo}/releases/download/${tag}/${basename(files.archive)}`,
    notes: notes.trim(),
  });
  const latest = join(dir, "latest.json");
  const sums = join(dir, "SHA256SUMS.txt");
  const notesFile = join(dir, "notes.md");
  writeFileSync(latest, `${JSON.stringify(manifest, null, 2)}\n`);
  writeFileSync(sums, withChecksum(readFileSync(join(before, "SHA256SUMS.txt"), "utf8"), basename(files.dmg), sha256(files.dmg)));
  writeFileSync(notesFile, notes);
  if (!publish) {
    log(`Ready in ${dir}; nothing was uploaded (--no-publish).`);
    return [];
  }

  if (!complete) must("upload the Intel files", "release", "upload", tag, "--repo", repo, "--clobber", ...packages);
  const uploaded = view().assets;
  for (const path of packages) {
    if (uploaded.find((asset) => asset.name === basename(path))?.digest !== `sha256:${sha256(path)}`) throw new Error(`${basename(path)} on ${tag} is not the file that was signed here; the manifests were not changed`);
  }
  must("update the manifests", "release", "upload", tag, "--repo", repo, "--clobber", latest, sums);
  if (notes !== current.body) must("update the notes", "release", "edit", tag, "--repo", repo, "--notes-file", notesFile);
  const channel = join(dir, "channel");
  mkdirSync(channel, { recursive: true });
  const readChannel = () => {
    must("read the beta channel", "release", "download", BETA_CHANNEL_TAG, "--repo", repo, "--pattern", "latest.json", "--dir", channel, "--clobber");
    return JSON.parse(readFileSync(join(channel, "latest.json"), "utf8"));
  };
  if (readChannel().version === version) {
    must("update the beta channel", "release", "upload", BETA_CHANNEL_TAG, "--repo", repo, "--clobber", latest);
    const offered = () => readChannel().platforms?.["darwin-x86_64"]?.signature === manifest.platforms["darwin-x86_64"].signature;
    let shown = offered();
    for (let attempt = 0; attempt < 4 && !shown; attempt += 1) {
      wait(15_000);
      shown = offered();
    }
    if (!shown) throw new Error("the beta channel does not show the Intel Mac entry yet; GitHub may still serve the old copy, run this again in a few minutes");
  }
  log(`✓ ${tag} on GitHub has the Intel Mac version, and its manifests offer it.`);
  return site ? toSite({ main: mainCheckout(), tag, version }) : [];
}

function cliRun(command, args, options = {}) {
  const windows = process.platform === "win32";
  const result = spawnSync(windows ? commandLine(command, args) : command, windows ? [] : args, { encoding: "utf8", stdio: options.capture ? "pipe" : "inherit", shell: windows, windowsHide: true });
  return { status: result.status, stdout: result.stdout ?? "", stderr: result.stderr ?? "" };
}

if (process.argv[1] && import.meta.url === pathToFileURL(process.argv[1]).href) {
  const args = process.argv.slice(2);
  const flags = args.filter((arg) => arg.startsWith("-"));
  const versions = args.filter((arg) => !arg.startsWith("-"));
  if (versions.length !== 1 || !/^v?\d+\.\d+\.\d+(-[0-9A-Za-z.]+)?$/.test(versions[0]) || flags.some((flag) => !["--no-publish", "--no-site"].includes(flag))) {
    console.error("usage: pnpm release:intel <version> [--no-publish] [--no-site]\n\nBuilds the Intel Mac version of a published release on GitHub Actions (or takes a run\nthat already built it), signs it here and adds it to that release, the update\nmanifests and the official site. Safe to run again.");
    process.exit(2);
  }
  try {
    Object.assign(process.env, loadSigningEnvironment());
    const version = versions[0].replace(/^v/, "");
    const problems = await addIntel(cliRun, { version, publish: !flags.includes("--no-publish"), site: !flags.includes("--no-site"), dir: join(mkdtempSync(join(tmpdir(), "fuyu-intel-")), version) });
    for (const problem of problems) console.error(`✗ ${problem}`);
    process.exit(problems.length ? 1 : 0);
  } catch (error) {
    console.error(`✗ ${error.message}`);
    process.exit(1);
  }
}
