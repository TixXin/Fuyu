#!/usr/bin/env node
import { spawnSync } from "node:child_process";
import { createHash } from "node:crypto";
import { copyFileSync, existsSync, mkdirSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { basename, join, resolve } from "node:path";
import { fileURLToPath } from "node:url";
import { parseArgs } from "node:util";
import { isPrerelease } from "../channel.mjs";
import { downloadCiBuild, signUpdate, startCiBuild } from "../ci-build.mjs";
import { macArchiveProblem } from "../mac-build.mjs";
import { loadSigningEnvironment } from "../release-signing.mjs";
import { signatureFileProblem } from "../signed-version.mjs";
import { BETA_CHANNEL, NOT_LATEST, REPO, STABLE_CHANNEL, WORKFLOW, assetNames, channelsFor, downloadUrl, manifest, notesPath, tagOf, versionIn } from "./plan.mjs";

const root = resolve(fileURLToPath(new URL("../../..", import.meta.url)));

const { values } = parseArgs({
  options: {
    plan: { type: "boolean", default: false },
    "no-publish": { type: "boolean", default: false },
    "no-share-image": { type: "boolean", default: false },
    revision: { type: "string", default: "origin/main" },
    run: { type: "string" },
    from: { type: "string" },
  },
});

function fail(message) {
  console.error(`\n✗ ${message}`);
  process.exit(1);
}

function run(command, args, { capture = false, allowFailure = false } = {}) {
  const result = spawnSync(command, args, { cwd: root, encoding: "utf8", stdio: capture ? "pipe" : "inherit", windowsHide: true });
  if (result.error) throw result.error;
  if (result.status !== 0 && !allowFailure) fail(`${command} ${args.join(" ")} failed${capture ? `: ${result.stderr.trim()}` : ""}`);
  return result;
}

const git = (...args) => run("git", args, { capture: true }).stdout.trim();

async function publishedOn(channel) {
  const response = await fetch(downloadUrl(channel, "latest.json"), { signal: AbortSignal.timeout(20_000), headers: { "user-agent": "fuyu-release" } });
  if (response.status === 404) return null;
  if (!response.ok) fail(`could not read ${channel}: it answered ${response.status}`);
  return String((await response.json()).version).replace(/^v/, "");
}

git("fetch", "--quiet", "origin", "main");
const revision = git("rev-parse", `${values.revision}^{commit}`);
if (run("git", ["merge-base", "--is-ancestor", revision, "origin/main"], { allowFailure: true }).status !== 0) fail(`${revision} is not on origin/main, so GitHub cannot build it`);
const version = versionIn(git("show", `${revision}:src/fuyu/app/Cargo.toml`));
const tag = tagOf(version);
const found = run("git", ["show", `${revision}:${notesPath(version)}`], { capture: true, allowFailure: true });
const notes = found.status === 0 ? found.stdout.trim() : "";
if (!notes) fail(`write ${notesPath(version)} and merge it before releasing ${version}`);

const published = { stable: await publishedOn(STABLE_CHANNEL), beta: await publishedOn(BETA_CHANNEL) };
let channels;
try {
  channels = channelsFor(version, published);
} catch (error) {
  fail(error.message);
}
if (run("gh", ["release", "view", tag, "--repo", REPO], { capture: true, allowFailure: true }).status === 0) fail(`the release ${tag} already exists`);

console.log(`Fuyu Next ${version} at ${revision}\n  release: ${tag}\n  channels: ${channels.join(", ")}`);
if (values.plan) process.exit(0);

Object.assign(process.env, loadSigningEnvironment());
if (!process.env.TAURI_SIGNING_PRIVATE_KEY?.trim()) fail("TAURI_SIGNING_PRIVATE_KEY is not set; the updates cannot be signed");
if (process.env.TAURI_SIGNING_PRIVATE_KEY_PASSWORD === undefined) fail("TAURI_SIGNING_PRIVATE_KEY_PASSWORD is not set");

const dir = join(root, "src/fuyu/app/target/publish", version);
rmSync(dir, { recursive: true, force: true });
mkdirSync(dir, { recursive: true });

const names = assetNames(version);
const path = (name) => join(dir, name);
const downloads = [names.setup, names.portable, names.dmg, names.archive];
if (values.from) {
  if (values.run) fail("--from and --run cannot be used together");
  const missing = downloads.filter((name) => !existsSync(join(resolve(values.from), name)));
  if (missing.length) fail(`${values.from} has no ${missing.join(", ")}`);
  for (const name of downloads) copyFileSync(join(resolve(values.from), name), path(name));
}
let runId = values.run ? Number(values.run) : null;
let since = null;
if (!values.from && !runId) {
  const started = startCiBuild(run, { workflow: WORKFLOW, repo: REPO, revision, version });
  if (started.problem) fail(started.problem);
  since = started.since;
}
for (const [label, artifact] of values.from ? [] : [["Windows", `fuyu-next-windows-${version}`], ["macOS", `fuyu-next-macos-${version}`]]) {
  const problem = downloadCiBuild(run, {
    workflow: WORKFLOW, label, repo: REPO, artifact, since, runId, revision, version, dir,
    onBuilt: (built) => { runId = built.databaseId; },
  });
  if (problem) fail(problem);
}

const badArchive = macArchiveProblem(path(names.archive), { appName: "Fuyu Next.app", binary: "Contents/MacOS/fuyu-next" });
if (badArchive) fail(badArchive);

const signatures = {};
for (const key of ["setup", "archive"]) {
  if (!signUpdate(path(names[key]), version)) fail(`could not sign ${names[key]}`);
  const problem = signatureFileProblem(`${path(names[key])}.sig`, version);
  if (problem) fail(problem);
  signatures[key] = readFileSync(`${path(names[key])}.sig`, "utf8").trim();
}

const date = new Date().toISOString().replace(/\.\d{3}Z$/, "Z");
writeFileSync(path("latest.json"), `${JSON.stringify(manifest({ version, notes, signatures, date }), null, 2)}\n`);
writeFileSync(path("notes.md"), `${notes}\n`);
writeFileSync(path("SHA256SUMS.txt"), `${downloads.map((name) => `${createHash("sha256").update(readFileSync(path(name))).digest("hex")}  ${name}`).join("\n")}\n`);

if (values["no-publish"]) {
  console.log(`\nBuilt and signed in ${dir}. Nothing was published (--no-publish).`);
  process.exit(0);
}

const assets = [...downloads, `${names.setup}.sig`, `${names.archive}.sig`, "latest.json", "SHA256SUMS.txt"].map(path);
run("gh", ["release", "create", tag, "--repo", REPO, "--target", revision, "--draft", ...NOT_LATEST, "--title", `Fuyu Next v${version}`, "--notes-file", path("notes.md"), ...assets]);
const releaseId = run("gh", ["release", "view", tag, "--repo", REPO, "--json", "databaseId", "--jq", ".databaseId"], { capture: true }).stdout.trim();
const remote = JSON.parse(run("gh", ["api", `repos/${REPO}/releases/${releaseId}`], { capture: true }).stdout);
for (const file of assets) {
  const asset = remote.assets.find((entry) => entry.name === basename(file));
  if (!asset || asset.state !== "uploaded" || asset.digest !== `sha256:${createHash("sha256").update(readFileSync(file)).digest("hex")}`) {
    fail(`${basename(file)} was not uploaded intact; ${tag} stays a draft`);
  }
}
run("gh", ["release", "edit", tag, "--repo", REPO, "--draft=false", ...NOT_LATEST]);

for (const channel of channels) {
  if (run("gh", ["release", "view", channel, "--repo", REPO], { capture: true, allowFailure: true }).status !== 0) {
    run("gh", ["release", "create", channel, "--repo", REPO, "--target", revision, ...NOT_LATEST, "--title", `Fuyu Next ${channel}`, "--notes", "请勿删除。装好的 Fuyu Next 靠这里的 latest.json 检查更新，删掉后所有用户检查更新都会报 404。Do not delete: installed copies of Fuyu Next read latest.json here to find updates."]);
  }
  run("gh", ["release", "upload", channel, path("latest.json"), "--repo", REPO, "--clobber"]);
  const now = await publishedOn(channel);
  if (now !== version) console.error(`! ${channel} answers ${now}, not ${version} yet; check it again in a few minutes`);
}

console.log(`\nPublished ${tag}${isPrerelease(version) ? " to the beta channel" : ""}: https://github.com/${REPO}/releases/tag/${tag}`);

if (!values["no-share-image"]) {
  const push = Boolean(process.env.FUYU_BOT_INBOX || process.env.FUYU_FUXI);
  const shared = run(process.execPath, [join("scripts", "release", "share-card.mjs"), version, "--next", "--no-open", "--no-copy", ...(push ? ["--push"] : [])], { allowFailure: true });
  if (shared.status !== 0) console.error(`! The share image did not reach every group; run pnpm release:share ${version} --next --no-open --push, leaving FUYU_BOT_INBOX or FUYU_FUXI empty for the group that already has it`);
  else if (!push) console.error("! The share image was not pushed: neither FUYU_BOT_INBOX nor FUYU_FUXI is set on this machine");
}
