import { existsSync, writeFileSync } from "node:fs";
import { join } from "node:path";
import { pathToFileURL } from "node:url";
import { prepareReleaseResources, releaseResources, verifyShippedResources } from "../plugins-v3/release-resources.mjs";
import { buildCli, verifyMacCli, withCli } from "../fuyu-cli/bundle.mjs";
import { runShortage, runStarved } from "../mq/runnerShortage.mjs";
import { ciRunTitle } from "./ci-artifact.mjs";
import { downloadCiBuild, signUpdate, startCiBuild } from "./ci-build.mjs";
import { releaseClock } from "./timing.mjs";

export { signerArgs } from "./ci-build.mjs";

export const MAC_WORKFLOW = "release-macos.yml";

export function macArtifact(version, arch = "aarch64") {
  return `fuyu-macos-${arch === "x64" ? "x64-" : ""}${version}`;
}

export function macOverlay() {
  return {
    bundle: withCli({ createUpdaterArtifacts: false, resources: releaseResources() }, "darwin"),
  };
}

export function verifyMacResources(appDir) {
  verifyShippedResources(join(appDir, "Contents", "Resources"));
  verifyMacCli(appDir);
}

export function macFiles(dir, version, arch = "aarch64") {
  const archive = join(dir, `Fuyu_${version}_${arch}.app.tar.gz`);
  return { archive, signature: `${archive}.sig`, dmg: join(dir, `Fuyu_${version}_${arch}.dmg`) };
}

export function startMacBuild(run, { repo, revision, version }) {
  return startCiBuild(run, { workflow: MAC_WORKFLOW, repo, revision, version });
}

const INTEL_RUN_KEPT_MS = 6 * 24 * 60 * 60_000;

export function findIntelRun(run, { repo, revision, version, now = Date.now() }) {
  const listed = run("gh", ["run", "list", "--repo", repo, "--workflow", MAC_WORKFLOW, "--limit", "40", "--json", "databaseId,createdAt,event,displayTitle,status,conclusion"], { capture: true, allowFailure: true });
  if (listed.status !== 0) return null;
  const title = ciRunTitle(MAC_WORKFLOW, version, revision, "x64");
  return JSON.parse(listed.stdout || "[]").find((found) => found.event === "workflow_dispatch" && found.displayTitle === title && now - Date.parse(found.createdAt) < INTEL_RUN_KEPT_MS && (found.status !== "completed" || found.conclusion === "success")) ?? null;
}

export function startIntelBuild(run, { repo, revision, version }) {
  const found = findIntelRun(run, { repo, revision, version });
  if (found) return { runId: found.databaseId };
  return startCiBuild(run, { workflow: MAC_WORKFLOW, repo, revision, version, inputs: { arch: "x64" } });
}

export function finishIntelBuild(run, { repo, version, revision, since, runId, dir, clock = releaseClock, shortage = () => false, wait }) {
  const arch = "x64";
  const problem = downloadCiBuild(run, { workflow: MAC_WORKFLOW, label: "Intel macOS", repo, artifact: macArtifact(version, arch), since, runId, revision, version, arch, dir, clock, shortage, wait });
  if (problem) return problem;
  const files = macFiles(dir, version, arch);
  if (!existsSync(files.archive) || !existsSync(files.dmg)) return `the Intel macOS build has no ${files.archive} or ${files.dmg}`;
  if (!signUpdate(files.archive, version) || !existsSync(files.signature)) return "could not sign the Intel macOS update package with the updater key";
  clock.done("Intel macOS signing", "The Intel macOS update package is signed for the updater.");
  return null;
}

export function handOver(local, { log = console.log } = {}) {
  const state = { handed: false, explained: false };
  state.shortage = (run, repo, runId) => {
    const why = local?.problem();
    if (!local || why) {
      if (why && !state.explained) log(`  Not building macOS on this machine: ${why}.`);
      state.explained = true;
      return runShortage(run, repo, runId);
    }
    state.handed = runStarved(run, repo, runId);
    return false;
  };
  return state;
}

export function finishMacBuild(run, { repo, version, revision, since, runId, dir, clock = releaseClock, onBuilt = null, local = null, wait }) {
  const fallback = handOver(local);
  const problem = downloadCiBuild(run, { workflow: MAC_WORKFLOW, label: "macOS", repo, artifact: macArtifact(version), since, runId, revision, version, dir, clock, onBuilt, shortage: fallback.shortage, wait });
  if (problem && fallback.handed) {
    console.log(`${clock.stamp()} GitHub had no macOS runner free and cancelled the build; building the Mac version on this machine instead.`);
    return local.build();
  }
  if (problem) return problem;
  const files = macFiles(dir, version);
  if (!existsSync(files.archive) || !existsSync(files.dmg)) return `the macOS build has no ${files.archive} or ${files.dmg}`;
  if (!signUpdate(files.archive, version) || !existsSync(files.signature)) return "could not sign the macOS update package with the updater key";
  clock.done("macOS signing", "The macOS update package is signed for the updater.");
  return null;
}

if (process.argv[1] && import.meta.url === pathToFileURL(process.argv[1]).href) {
  const [command, arg] = process.argv.slice(2);
  try {
    if (command === "config") {
      writeFileSync("src/desktop/tauri/tauri.release.conf.json", `${JSON.stringify(macOverlay(), null, 2)}\n`);
      await prepareReleaseResources();
      buildCli({ platform: "darwin" });
    } else if (command === "verify") {
      if (!arg) throw new Error("usage: node scripts/release/mac-build.mjs verify <appDir>");
      verifyMacResources(arg);
    } else {
      throw new Error("usage: node scripts/release/mac-build.mjs config|verify [appDir]");
    }
  } catch (error) {
    console.error(`::error::${error.message}`);
    process.exit(1);
  }
}
