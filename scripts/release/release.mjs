import { spawnSync } from "node:child_process";
import { createHash } from "node:crypto";
import { existsSync, mkdirSync, readFileSync, readdirSync, rmSync, writeFileSync } from "node:fs";
import { basename, dirname, join } from "node:path";
import { commandLine } from "./command-line.mjs";
import { isPrerelease } from "./channel.mjs";
import { downloadLinks, DRAFT_MARKER } from "./notes-draft.mjs";
import { releaseArgsProblem, RELEASE_USAGE } from "./release-args.mjs";
import { readVersion, VERSION_FILES } from "./versions.mjs";
import { msiNames, msiVersion } from "./msi-version.mjs";
import { loadSigningEnvironment } from "./release-signing.mjs";
import { smokeTest } from "./smoke-test.mjs";
import { GIVE_UP_ENV, SHORTAGE_LIMIT_MS } from "./ci-build.mjs";
import { finishMacBuild, macFiles, startMacBuild } from "./mac-build.mjs";
import { buildMacHere, localMacProblem } from "./mac-local.mjs";
import { buildWindowsRemote, windowsRemoteProblem } from "./windows-remote.mjs";
import { finishWindowsBuild, stageWindowsMsix, startWindowsBuild, windowsFiles, writeWindowsMsix, writeWindowsPortable } from "./windows-build.mjs";
import { checkExe } from "./comctl32-check.mjs";
import { changedFiles, dropRun, forgetPrebuild, matchingPrebuild, OUTSIDE_INSTALLER, readPrebuild, rememberBuild, reusedRuns } from "./prebuild.mjs";
import { forgetPrefetch, PLATFORMS, prefetchSummary, readyPrefetch, smokeAhead, takePrefetched } from "./prefetch.mjs";
import { releaseClock } from "./timing.mjs";
import { publishToSite, siteDown } from "./site-import.mjs";
import { createNotifier } from "./notify.mjs";
import { installLocally, renderShareImage, tellShippedIssues, updateBetaChannel, verifyChannels } from "./post-publish.mjs";
import { lockHeld, takeLock } from "../build-exe.mjs";
import { mainCheckout, PUBLISH_DIR, targetDir } from "../build-dirs.mjs";

const CONFIG = "src/desktop/tauri/tauri.conf.json";
const OVERLAY = "src/desktop/tauri/tauri.release.conf.json";
const PUBLISH_TARGET = targetDir(mainCheckout(), PUBLISH_DIR);
const RELEASE_DIR = join(PUBLISH_TARGET, "release");
const BUNDLE_DIR = join(RELEASE_DIR, "bundle", "nsis");
const MSI_DIR = join(RELEASE_DIR, "bundle", "msi");
const MSI_OVERLAY = join(RELEASE_DIR, "msi-version.conf.json");
const MAC_DIR = join(RELEASE_DIR, "macos");
const PUBLISH_LOCK = join(PUBLISH_TARGET, ".release.lock");
const REPO = "TixXin/fuyu";

const args = process.argv.slice(2);
const argsProblem = releaseArgsProblem(args);
if (argsProblem) {
  if (argsProblem.unknown) console.error(`✗ Unknown argument${argsProblem.unknown.length > 1 ? "s" : ""}: ${argsProblem.unknown.join(" ")}. Nothing was built or published.\n`);
  console.log(RELEASE_USAGE);
  process.exit(argsProblem.help ? 0 : 2);
}
const baseFlag = args.indexOf("--base-url");
const baseUrl = baseFlag >= 0 ? args[baseFlag + 1] : "";
const upload = !args.includes("--no-upload");
const issueComments = !args.includes("--no-issue-comments");
const smoke = !args.includes("--no-smoke-test");
const local = args.includes("--local");
const windowsRemote = local && process.platform === "darwin";
const macHere = args.includes("--mac-local") || windowsRemote;
const withMac = (upload || macHere) && !args.includes("--no-mac");
const shareImage = !args.includes("--no-share-image");
const usePrebuild = !args.includes("--no-prebuild");
const toSite = !args.includes("--no-site");
let notify = null;
process.on("exit", (code) => {
  const table = releaseClock.table();
  for (const line of table) console.log(line);
  if (!notify) return;
  if (code === 0) notify.finished(table.length ? `${table.at(-1).trim()}` : "Done.");
  else notify.problem(`pnpm release stopped with exit code ${code}; see the log.`);
});

if (baseFlag >= 0 && (!baseUrl || !URL.canParse(baseUrl) || new URL(baseUrl).protocol !== "https:")) {
  fail("--base-url requires a valid HTTPS URL.");
}
try {
  Object.assign(process.env, loadSigningEnvironment());
} catch (error) {
  fail(error.message);
}

function fail(message) {
  console.error(`\n✗ ${message}`);
  notify?.problem(message);
  process.exit(1);
}

function run(command, commandArgs, options = {}) {
  const windows = process.platform === "win32";
  const result = spawnSync(windows ? commandLine(command, commandArgs) : command, windows ? [] : commandArgs, {
    stdio: options.capture ? "pipe" : "inherit",
    encoding: "utf8",
    shell: windows,
    windowsHide: true,
    env: options.env ? { ...process.env, ...options.env } : process.env,
  });
  if (result.error) fail(`${command} failed: ${result.error.message}`);
  if (!options.allowFailure && result.status !== 0) {
    process.exit(result.status ?? 1);
  }
  return result;
}

const versions = Object.entries(VERSION_FILES).map(([kind, path]) => [path, readVersion(kind, readFileSync(path, "utf8"))]);
const version = versions.find(([path]) => path === CONFIG)[1];
if (!version || versions.some(([, found]) => found !== version)) {
  fail(
    `Version mismatch: ${versions.map(([path, found]) => `${path}=${found}`).join(", ")}.\n` +
      "Set them together with pnpm release:version <version>.",
  );
}

const tag = `v${version}`;
if (upload) {
  notify = createNotifier({ prefix: `Fuyu ${tag} · ` });
  releaseClock.listen((line) => notify.step(line));
  console.log(notify.enabled ? "Phone notices go to Bark." : "Bark is not set up on this machine (see docs/features/updater.md); no phone notices.");
  notify.step(`Releasing ${tag}.`);
}
const notesFile = `docs/releases/${tag}.md`;
if (!existsSync(notesFile)) fail(`Missing release notes: ${notesFile}`);
if (readFileSync(notesFile, "utf8").includes(DRAFT_MARKER)) {
  fail(`${notesFile} is still the draft pnpm release:version wrote: rewrite it for users and delete the draft marker.`);
}
const links = downloadLinks(version);
const notesText = readFileSync(notesFile, "utf8");
if (!notesText.includes(links.zh) || !notesText.includes(links.en)) {
  fail(`${notesFile} must open both halves with the download links pnpm release:version wrote:\n${links.zh}\n${links.en}`);
}

if (!process.env.TAURI_UPDATER_PUBKEY?.trim()) {
  fail("TAURI_UPDATER_PUBKEY is not set; the built app would reject every update.");
}
if (!process.env.TAURI_SIGNING_PRIVATE_KEY?.trim()) {
  fail("TAURI_SIGNING_PRIVATE_KEY is not set; cannot sign the updater artifacts.");
}
if (process.env.TAURI_SIGNING_PRIVATE_KEY_PASSWORD === undefined) {
  fail(
    "TAURI_SIGNING_PRIVATE_KEY_PASSWORD is not set. Use an empty string for keys without a password,\n" +
      'otherwise the build waits for interactive input: $env:TAURI_SIGNING_PRIVATE_KEY_PASSWORD = ""',
  );
}

if (upload) {
  const watched = local ? [] : ["--", ...Object.values(VERSION_FILES), notesFile];
  const dirty = run("git", ["status", "--porcelain", ...watched], { capture: true }).stdout;
  if (dirty.trim()) fail(`Working tree has uncommitted changes${local ? "" : " to the version or the notes"}:\n${dirty}`);
  const auth = run("gh", ["auth", "status"], { capture: true, allowFailure: true });
  if (auth.status !== 0) fail("gh is not authenticated. Run `gh auth login` first.");
  const existing = run("gh", ["release", "view", tag, "--repo", REPO], { capture: true, allowFailure: true });
  if (existing.status === 0) fail(`Release ${tag} already exists. Bump the version instead of replacing published update packages.`);
  let holder = null;
  try {
    holder = JSON.parse(readFileSync(PUBLISH_LOCK, "utf8"));
  } catch {
  }
  if (lockHeld(holder)) fail(`Another pnpm release (pid ${holder.pid}) has been running since ${new Date(holder.since).toLocaleTimeString()}. Let it finish, or stop it first; two releases at once would publish twice.`);
  const down = toSite ? await siteDown() : null;
  if (down) {
    console.error(`\n! ${down}`);
    notify?.problem(down);
  }
}

let macBuild = null;
let windowsBuild = null;
let prebuilt = null;
let record = null;
const macLocal = { problem: () => localMacProblem(run), build: () => buildMacHere(run, { version, dir: MAC_DIR, target: PUBLISH_TARGET }) };
if (withMac && macHere) {
  const why = macLocal.problem();
  if (why) fail(`${windowsRemote ? "--local" : "--mac-local"}: ${why}.\nNothing was built or published.`);
  macBuild = { here: true };
}
if (windowsRemote) {
  const why = windowsRemoteProblem();
  if (why) fail(`--local: ${why}.\nNothing was built or published.`);
}
if ((withMac && !macHere) || !local) {
  const revision = run("git", ["rev-parse", "HEAD"], { capture: true }).stdout.trim();
  const remote = run("git", ["branch", "-r", "--contains", revision], { capture: true, allowFailure: true }).stdout;
  if (!remote.includes("origin/")) fail(`${revision} is not on GitHub yet, so GitHub Actions cannot build it. Land it first, or pass --local --no-mac.`);
  const tree = run("git", ["rev-parse", "HEAD^{tree}"], { capture: true }).stdout.trim();
  const saved = usePrebuild ? readPrebuild() : null;
  prebuilt = matchingPrebuild(saved, { version, tree, changed: saved?.revision && saved.tree !== tree ? changedFiles(run, saved.revision) : null });
  if (prebuilt && prebuilt.tree !== tree) console.log(`Main moved on since the prebuild at ${prebuilt.revision.slice(0, 8)}, but only in files the installer does not ship (${OUTSIDE_INSTALLER.join(", ")}), so its builds still count.`);
  record = prebuilt ?? { version, revision, tree, at: new Date().toISOString() };
  const reused = reusedRuns(prebuilt, { windows: !local, mac: withMac && !macHere }, REPO);
  for (const line of reused.lines) console.log(line);
  if (withMac && !macHere) {
    macBuild = reused.mac ?? startMacBuild(run, { repo: REPO, revision, version });
    if (macBuild.problem) fail(`${macBuild.problem}\nPass --no-mac to release Windows only.`);
  }
  if (!local) {
    windowsBuild = reused.windows ?? startWindowsBuild(run, { repo: REPO, revision, version });
    if (windowsBuild.problem) fail(`${windowsBuild.problem}\nPass --local to build Windows on this machine.`);
  }
  const started = [windowsBuild?.since && "Windows", macBuild?.since && "macOS"].filter(Boolean);
  if (started.length) console.log(`Started on GitHub Actions: ${started.join(" and ")} build.`);
}

releaseClock.done("checks", "Version, notes, signing keys and GitHub are ready.");
takeLock(PUBLISH_LOCK);
process.env[GIVE_UP_ENV] = String(Date.now() + SHORTAGE_LIMIT_MS);
process.on("exit", () => rmSync(PUBLISH_LOCK, { force: true }));
if (prebuilt) await readyPrefetch(prebuilt, [windowsBuild && "windows", macBuild?.runId && "mac"].filter(Boolean), { version });
const windowsAhead = windowsBuild && takeAhead("windows", RELEASE_DIR);
if (windowsBuild && !windowsAhead) {
  const problem = finishWindowsBuild(run, { repo: REPO, version, since: windowsBuild.since, runId: windowsBuild.runId, releaseDir: RELEASE_DIR, onBuilt: succeeded("windows") });
  if (problem) failBuild("windows", `${problem}\nNothing was published. Fix it, or pass --local to build Windows on this machine${windowsBuild.runId ? ", or --no-prebuild to build again" : ""}.`);
} else if (windowsRemote) {
  const problem = buildWindowsRemote({ version, releaseDir: RELEASE_DIR });
  if (problem) fail(`${problem}\nNothing was published. Drop --local to build Windows on GitHub Actions.`);
} else if (!windowsBuild) {
  await buildLocally();
  releaseClock.done("Windows local build", "Built Windows on this machine.");
}
if (windowsBuild) keepBuild("windows", record.windows, windowsAhead ? null : RELEASE_DIR);

function keepBuild(platform, runId, dir) {
  try {
    record = rememberBuild(record, platform, runId, { version, dir });
  } catch (error) {
    console.error(`  Could not keep the ${PLATFORMS[platform].label} build for a rerun: ${error.message}`);
  }
}

function succeeded(platform) {
  return ({ databaseId }) => keepBuild(platform, databaseId, null);
}

function failBuild(platform, message) {
  if (Number.isInteger(record?.[platform]) && !record.built?.includes(platform)) {
    try {
      record = dropRun(record, platform);
    } catch {
    }
  }
  fail(message);
}

function takeAhead(platform, dest) {
  if (!Number.isInteger(prebuilt?.[platform])) return false;
  const { label } = PLATFORMS[platform];
  const taken = takePrefetched(platform, { record: prebuilt, version, dest });
  if (taken.problem) {
    console.log(`  Not using the ${label} build downloaded ahead: ${taken.problem}. Downloading it now.`);
    return false;
  }
  releaseClock.done(`${label} downloaded ahead`, `Using the ${label} build downloaded and signed ahead; its SHA-256 match. Back then:`);
  for (const line of prefetchSummary(taken.manifest)) console.log(line);
  return true;
}

async function buildLocally() {
  run("node", ["scripts/release/prepare-release-config.mjs"]);
  const configs = ["--config", OVERLAY];
  let wixVersion;
  try {
    wixVersion = msiVersion(version);
  } catch (error) {
    fail(error.message);
  }
  if (wixVersion) {
    mkdirSync(dirname(MSI_OVERLAY), { recursive: true });
    writeFileSync(MSI_OVERLAY, `${JSON.stringify({ bundle: { windows: { wix: { version: wixVersion } } } })}\n`);
    configs.push("--config", MSI_OVERLAY);
    console.log(`MSI version for ${version}: ${wixVersion}`);
  }
  run("pnpm", ["tauri", "build", "--ci", ...configs, "--bundles", "nsis,msi"], { env: { CARGO_TARGET_DIR: PUBLISH_TARGET } });
  const exe = windowsFiles(RELEASE_DIR, version).exe;
  const problems = checkExe(exe);
  if (problems.length) fail(`${exe}: ${problems.join("; ")}\nNothing was published.`);
  writeWindowsPortable(RELEASE_DIR, version);
  await writeWindowsMsix(RELEASE_DIR, version);
}

const macAhead = macBuild && !macBuild.here && takeAhead("mac", MAC_DIR);
if (macBuild && !macAhead) {
  rmSync(MAC_DIR, { recursive: true, force: true });
  const problem = macBuild.here ? macLocal.build() : finishMacBuild(run, { repo: REPO, version, since: macBuild.since, runId: macBuild.runId, dir: MAC_DIR, onBuilt: succeeded("mac"), local: process.platform === "darwin" ? macLocal : null });
  if (problem) failBuild("mac", `${problem}\nNothing was published${windowsBuild ? "; the Windows build is kept, so running pnpm release again reuses it instead of building it again" : ""}. Fix it, or pass --no-mac to release Windows only.`);
}
if (macBuild && !macBuild.here && record.built?.includes("mac")) keepBuild("mac", record.mac, macAhead ? null : MAC_DIR);

const latestArgs = ["scripts/release/make-latest-json.mjs", "--notes-file", notesFile, "--release-dir", RELEASE_DIR];
if (macBuild) latestArgs.push("--mac-dir", MAC_DIR);
if (baseUrl) latestArgs.push("--base-url", baseUrl);
run("node", latestArgs);

const installer = readdirSync(BUNDLE_DIR).find((name) => name.endsWith(`_${version}_x64-setup.exe`));
if (!installer) fail(`Missing installer in ${BUNDLE_DIR}.`);
const msi = readdirSync(MSI_DIR).find((name) => msiNames(version).some((suffix) => name.endsWith(suffix)));
if (!msi) fail(`Missing MSI installer in ${MSI_DIR}.`);
const installers = [`${BUNDLE_DIR}/${installer}`, `${MSI_DIR}/${msi}`];
const portable = windowsFiles(RELEASE_DIR, version).portable;
if (!existsSync(portable)) fail(`Missing the portable zip ${portable}.`);
const mac = macBuild ? macFiles(MAC_DIR, version) : null;
const downloads = [...installers, portable, ...(mac ? [mac.dmg] : [])];
const checksumPath = `${BUNDLE_DIR}/SHA256SUMS.txt`;
writeFileSync(checksumPath, downloads.map((path) =>
  `${createHash("sha256").update(readFileSync(path)).digest("hex")}  ${basename(path)}`,
).join("\n") + "\n");
releaseClock.done("manifest", "latest.json and SHA256SUMS.txt are written.");

if (!upload) {
  console.log("");
  releaseClock.done("done", `Built v${version}. NSIS: ${BUNDLE_DIR}; MSI: ${MSI_DIR} (--no-upload).`);
  process.exit(0);
}

const assets = [
  ...installers, ...installers.map((path) => `${path}.sig`), portable,
  ...(mac ? [mac.dmg, mac.archive, mac.signature] : []),
  `${BUNDLE_DIR}/latest.json`, checksumPath,
];
const revision = run("git", ["rev-parse", "HEAD"], { capture: true }).stdout.trim();
const prerelease = isPrerelease(version);
run("gh", [
  "release", "create", tag, "--repo", REPO, "--target", revision, "--draft",
  ...(prerelease ? ["--prerelease"] : []),
  "--title", tag, "--notes-file", notesFile, ...assets,
]);
const releaseId = run("gh", ["release", "view", tag, "--repo", REPO, "--json", "databaseId", "--jq", ".databaseId"], { capture: true }).stdout.trim();
const remote = JSON.parse(run("gh", ["api", `repos/${REPO}/releases/${releaseId}`], { capture: true }).stdout);
for (const path of assets) {
  const name = basename(path);
  const asset = remote.assets.find((entry) => entry.name === name);
  const digest = `sha256:${createHash("sha256").update(readFileSync(path)).digest("hex")}`;
  if (!asset || asset.state !== "uploaded" || asset.digest !== digest) {
    fail(`Uploaded asset verification failed for ${name}. The release remains a draft.`);
  }
}
releaseClock.done("upload", `The draft release has all ${assets.length} files and their SHA-256 match.`);
if (smoke) {
  const problem = smokeTest(run, tag, REPO, { ahead: prebuilt ? smokeAhead(prebuilt) : null });
  if (problem) fail(`${problem}\nThe release remains a draft; fix it and release a new version, or delete the draft.`);
  releaseClock.done("smoke test", "The installer installs and starts on a clean Windows runner.");
}
run("gh", [
  "release", "edit", tag, "--repo", REPO, "--draft=false",
  ...(prerelease ? ["--prerelease", "--latest=false"] : ["--latest"]),
]);
console.log("");
releaseClock.done("publish", `Published ${tag}${prerelease ? " as a pre-release (beta channel only)" : ""}.`);

forgetPrebuild();
forgetPrefetch();
const steps = { run, fail, notify, version, tag, prerelease };
const siteImport = toSite ? publishToSite({ main: mainCheckout(), tag, version }) : Promise.resolve([]);
installLocally(steps);
const stagedMsix = stageWindowsMsix(RELEASE_DIR, version, targetDir(mainCheckout(), "msix"));
if (stagedMsix) console.log(`Microsoft Store package ready: ${stagedMsix} (upload in Partner Center).`);

updateBetaChannel(revision, steps);
verifyChannels(steps);
if (issueComments) await tellShippedIssues(revision, steps);
releaseClock.mark("issue comments");
if (shareImage) renderShareImage(steps);
releaseClock.mark("share image");
const siteProblems = await siteImport;
if (siteProblems.length === 0 && toSite) releaseClock.done("official site", `The official site offers ${tag}.`);
else releaseClock.mark("official site");
if (siteProblems.length > 0) {
  console.error(`\n✗ ${tag} is on GitHub, but the official site is behind:\n${siteProblems.join("\n")}`);
  process.exitCode = 1;
}

