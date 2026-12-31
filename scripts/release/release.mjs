import { spawnSync } from "node:child_process";
import { createHash } from "node:crypto";
import { existsSync, mkdirSync, readFileSync, readdirSync, rmSync, writeFileSync } from "node:fs";
import { basename, dirname, join } from "node:path";
import { commandLine } from "./command-line.mjs";
import { isPrerelease } from "./channel.mjs";
import { downloadLinks, DRAFT_MARKER, intelNotes } from "./notes-draft.mjs";
import { releaseArgsProblem, RELEASE_USAGE } from "./release-args.mjs";
import { readVersion, VERSION_FILES } from "./versions.mjs";
import { msiNames, msiVersion } from "./msi-version.mjs";
import { loadSigningEnvironment } from "./release-signing.mjs";
import { smokePlan, smokeTest, startMacSmoke } from "./smoke-test.mjs";
import { GIVE_UP_ENV, SHORTAGE_LIMIT_MS } from "./ci-build.mjs";
import { macFiles } from "./mac-build.mjs";
import { addIntel, intelCommand } from "./intel.mjs";
import { buildMacHere, localMacProblem } from "./mac-local.mjs";
import { stageWindowsMsix, windowsFiles, writeWindowsMsix, writeWindowsPortable } from "./windows-build.mjs";
import { checkExe } from "./comctl32-check.mjs";
import { forgetPrebuild } from "./prebuild.mjs";
import { forgetPrefetch, smokeAhead } from "./prefetch.mjs";
import { finishBuilds, startBuilds } from "./builds.mjs";
import { releaseClock } from "./timing.mjs";
import { publishToSite, siteDown } from "./site-import.mjs";
import { createNotifier } from "./notify.mjs";
import { installLocally, renderShareImage, tellShippedIssues, updateBetaChannel, verifyChannels } from "./post-publish.mjs";
import { updateHomebrewTap } from "./homebrew-tap.mjs";
import { lockHeld, takeLock } from "../build/build-exe.mjs";
import { mainCheckout, PUBLISH_DIR, targetDir } from "../build/build-dirs.mjs";

const CONFIG = "src/desktop/tauri/tauri.conf.json";
const OVERLAY = "src/desktop/tauri/tauri.release.conf.json";
const PUBLISH_TARGET = targetDir(mainCheckout(), PUBLISH_DIR);
const RELEASE_DIR = join(PUBLISH_TARGET, "release");
const BUNDLE_DIR = join(RELEASE_DIR, "bundle", "nsis");
const MSI_DIR = join(RELEASE_DIR, "bundle", "msi");
const MSI_OVERLAY = join(RELEASE_DIR, "msi-version.conf.json");
const MAC_DIR = join(RELEASE_DIR, "macos");
const INTEL_DIR = join(RELEASE_DIR, "macos-x64");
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
const withIntel = upload && withMac && !args.includes("--no-intel");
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
const linkChoices = [downloadLinks(version), ...(args.includes("--no-mac") ? [downloadLinks(version, { mac: false })] : [])];
const notesText = readFileSync(notesFile, "utf8");
if (!linkChoices.some((links) => notesText.includes(links.zh) && notesText.includes(links.en))) {
  fail(`${notesFile} must open both halves with the download links pnpm release:version wrote:\n${linkChoices.at(-1).zh}\n${linkChoices.at(-1).en}`);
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

const macLocal = { problem: () => localMacProblem(run), build: () => buildMacHere(run, { version, dir: MAC_DIR, target: PUBLISH_TARGET }) };
const buildOptions = { withMac, macHere, local, windowsRemote, usePrebuild, withIntel };
const builds = startBuilds({ run, fail, version, repo: REPO, options: buildOptions, macLocal });
const { macBuild, prebuilt } = builds;

releaseClock.done("checks", "Version, notes, signing keys and GitHub are ready.");
takeLock(PUBLISH_LOCK);
process.env[GIVE_UP_ENV] = String(Date.now() + SHORTAGE_LIMIT_MS);
process.on("exit", () => rmSync(PUBLISH_LOCK, { force: true }));
const built = await finishBuilds(builds, { run, fail, version, repo: REPO, options: buildOptions, dirs: { releaseDir: RELEASE_DIR, macDir: MAC_DIR, intelDir: INTEL_DIR }, macLocal, buildLocally });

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

const publishedNotes = built.intel ? join(RELEASE_DIR, "release-notes.md") : notesFile;
if (built.intel) writeFileSync(publishedNotes, intelNotes(notesText, version));
const latestArgs = ["scripts/release/make-latest-json.mjs", "--notes-file", publishedNotes, "--release-dir", RELEASE_DIR];
if (macBuild) latestArgs.push("--mac-dir", MAC_DIR);
if (built.intel) latestArgs.push("--mac-intel-dir", INTEL_DIR);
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
const intel = built.intel ? macFiles(INTEL_DIR, version, "x64") : null;
const downloads = [...installers, portable, ...(mac ? [mac.dmg] : []), ...(intel ? [intel.dmg] : [])];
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
  ...(intel ? [intel.dmg, intel.archive, intel.signature] : []),
  `${BUNDLE_DIR}/latest.json`, checksumPath,
];
const revision = run("git", ["rev-parse", "HEAD"], { capture: true }).stdout.trim();
const prerelease = isPrerelease(version);
run("gh", [
  "release", "create", tag, "--repo", REPO, "--target", revision, "--draft",
  ...(prerelease ? ["--prerelease"] : []),
  "--title", tag, "--notes-file", publishedNotes, ...assets,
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
const smokeSteps = smokePlan({ smoke, mac, prerelease });
if (smokeSteps.windows) {
  const problem = smokeTest(run, tag, REPO, { ahead: prebuilt ? smokeAhead(prebuilt) : null });
  if (problem) fail(`${problem}\nThe release remains a draft; fix it and release a new version, or delete the draft.`);
  releaseClock.done("smoke test", "The installer installs and starts on a clean Windows runner.");
  if (smokeSteps.macBefore) {
    const macProblem = smokeTest(run, tag, REPO, { platform: "macos" });
    if (macProblem) fail(`${macProblem}\nThe release remains a draft; fix it and release a new version, or delete the draft.`);
    releaseClock.done("macOS smoke test", "The dmg is signed, notarized and stapled, and its app starts on a macOS runner.");
  }
}
run("gh", [
  "release", "edit", tag, "--repo", REPO, "--draft=false",
  ...(prerelease ? ["--prerelease", "--latest=false"] : ["--latest"]),
]);
console.log("");
releaseClock.done("publish", `Published ${tag}${prerelease ? " as a pre-release (beta channel only)" : ""}.`);
if (smokeSteps.macAfter) console.log(startMacSmoke(run, tag, REPO));

forgetPrebuild();
forgetPrefetch();
const steps = { run, fail, notify, version, tag, prerelease, withMac: Boolean(mac), withIntel: built.intel };
const siteImport = toSite ? publishToSite({ main: mainCheckout(), tag, version }) : Promise.resolve([]);
installLocally(steps);
const stagedMsix = stageWindowsMsix(RELEASE_DIR, version, targetDir(mainCheckout(), "msix"));
if (stagedMsix) console.log(`Microsoft Store package ready: ${stagedMsix} (upload in Partner Center).`);

updateBetaChannel(revision, steps);
verifyChannels(steps);
updateHomebrewTap({ ...steps, dmg: mac?.dmg });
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
if (built.intelLater) {
  let problems;
  delete process.env[GIVE_UP_ENV];
  try {
    problems = await addIntel(run, { version, repo: REPO, site: toSite && siteProblems.length === 0, dir: INTEL_DIR });
  } catch (error) {
    problems = [error.message];
  }
  if (problems.length === 0) releaseClock.done("Intel macOS", `${tag} now has the Intel Mac version too.`);
  else {
    const message = `${tag} is published, but its Intel Mac version is not complete: ${problems.join("; ")}\nAdd it later with ${intelCommand(version)}.`;
    console.error(`\n✗ ${message}`);
    notify?.problem(message);
    process.exitCode = 1;
  }
}
