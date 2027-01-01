import { rmSync } from "node:fs";
import { findIntelRun, finishIntelBuild, finishMacBuild, startIntelBuild, startMacBuild } from "./mac-build.mjs";
import { buildWindowsRemote, windowsRemoteProblem } from "./windows-remote.mjs";
import { finishWindowsBuild, startWindowsBuild } from "./windows-build.mjs";
import { changedFiles, dropRun, matchingPrebuild, OUTSIDE_INSTALLER, readPrebuild, rememberBuild, reusedRuns } from "./prebuild.mjs";
import { builtRevision, PLATFORMS, prefetchSummary, readyPrefetch, takePrefetched } from "./prefetch.mjs";
import { releaseClock } from "./timing.mjs";

export const GITHUB = { startMacBuild, finishMacBuild, startIntelBuild, findIntelRun, finishIntelBuild, startWindowsBuild, finishWindowsBuild, readyPrefetch };

export function startBuilds({ run, fail, version, repo, options, macLocal, gh = GITHUB, paths = {} }) {
  const { withMac, macHere, local, windowsRemote, usePrebuild, withIntel } = options;
  let macBuild = null;
  let intelBuild = null;
  let windowsBuild = null;
  let prebuilt = null;
  let record = null;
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
    const saved = usePrebuild ? readPrebuild(paths.prebuild) : null;
    prebuilt = matchingPrebuild(saved, { version, tree, changed: saved?.revision && saved.tree !== tree ? changedFiles(run, saved.revision) : null });
    if (prebuilt && prebuilt.tree !== tree) console.log(`Main moved on since the prebuild at ${prebuilt.revision.slice(0, 8)}, but only in files the installer does not ship (${OUTSIDE_INSTALLER.join(", ")}), so its builds still count.`);
    record = prebuilt ?? { version, revision, tree, at: new Date().toISOString() };
    const reused = reusedRuns(prebuilt, { windows: !local, mac: withMac && !macHere }, repo);
    for (const line of reused.lines) console.log(line);
    if (withMac && !macHere) {
      macBuild = reused.mac ? { ...reused.mac, revision: builtRevision(record, "mac") } : { ...gh.startMacBuild(run, { repo, revision, version }), revision };
      if (macBuild.problem) fail(`${macBuild.problem}\nPass --no-mac to release Windows only.`);
    }
    if (!local) {
      windowsBuild = reused.windows ? { ...reused.windows, revision: builtRevision(record, "windows") } : { ...gh.startWindowsBuild(run, { repo, revision, version }), revision };
      if (windowsBuild.problem) fail(`${windowsBuild.problem}\nPass --local to build Windows on this machine.`);
    }
    const started = [windowsBuild?.since && "Windows", macBuild?.since && "macOS"].filter(Boolean);
    if (started.length) console.log(`Started on GitHub Actions: ${started.join(" and ")} build.`);
  }
  if (withMac && withIntel) {
    const revision = macBuild.revision ?? run("git", ["rev-parse", "HEAD"], { capture: true }).stdout.trim();
    intelBuild = { ...gh.startIntelBuild(run, { repo, revision, version }), revision };
    if (intelBuild.problem) console.error(`  The Intel Mac build did not start, it is tried again after publishing: ${intelBuild.problem}`);
    else console.log(intelBuild.runId ? `Using the Intel Mac build that already ran or is running for this commit: https://github.com/${repo}/actions/runs/${intelBuild.runId}` : "Started on GitHub Actions: Intel macOS build.");
  }
  return { macBuild, intelBuild, windowsBuild, prebuilt, record };
}

export async function finishBuilds(started, { run, fail, version, repo, options, dirs, macLocal, buildLocally, gh = GITHUB, paths = {} }) {
  const { macBuild, intelBuild, windowsBuild, prebuilt } = started;
  let { record } = started;
  const { windowsRemote, platform = process.platform } = options;
  const { releaseDir, macDir, intelDir } = dirs;

  function keepBuild(kind, runId, dir) {
    try {
      record = rememberBuild(record, kind, runId, { version, revision: { windows: windowsBuild, mac: macBuild }[kind]?.revision, dir, file: paths.prebuild, root: paths.prefetch });
    } catch (error) {
      console.error(`  Could not keep the ${PLATFORMS[kind].label} build for a rerun: ${error.message}`);
    }
  }

  function succeeded(kind) {
    return ({ databaseId }) => keepBuild(kind, databaseId, null);
  }

  function failBuild(kind, message) {
    if (Number.isInteger(record?.[kind]) && !record.built?.includes(kind)) {
      try {
        record = dropRun(record, kind, { file: paths.prebuild });
      } catch {
      }
    }
    fail(message);
  }

  function takeAhead(kind, dest) {
    if (!Number.isInteger(prebuilt?.[kind])) return false;
    const { label } = PLATFORMS[kind];
    const taken = takePrefetched(kind, { record: prebuilt, version, dest, root: paths.prefetch });
    if (taken.problem) {
      console.log(`  Not using the ${label} build downloaded ahead: ${taken.problem}. Downloading it now.`);
      return false;
    }
    releaseClock.done(`${label} downloaded ahead`, `Using the ${label} build downloaded and signed ahead; its SHA-256 match. Back then:`);
    for (const line of prefetchSummary(taken.manifest)) console.log(line);
    return true;
  }

  if (prebuilt) await gh.readyPrefetch(prebuilt, [windowsBuild && "windows", macBuild?.runId && "mac"].filter(Boolean), { version, root: paths.prefetch });
  const windowsAhead = windowsBuild && takeAhead("windows", releaseDir);
  if (windowsBuild && !windowsAhead) {
    const problem = gh.finishWindowsBuild(run, { repo, version, revision: windowsBuild.revision, since: windowsBuild.since, runId: windowsBuild.runId, releaseDir, onBuilt: succeeded("windows") });
    if (problem) failBuild("windows", `${problem}\nNothing was published. Fix it, or pass --local to build Windows on this machine${windowsBuild.runId ? ", or --no-prebuild to build again" : ""}.`);
  } else if (windowsRemote) {
    const problem = buildWindowsRemote({ version, releaseDir });
    if (problem) fail(`${problem}\nNothing was published. Drop --local to build Windows on GitHub Actions.`);
  } else if (!windowsBuild) {
    await buildLocally();
    releaseClock.done("Windows local build", "Built Windows on this machine.");
  }
  if (windowsBuild) keepBuild("windows", record.windows, windowsAhead ? null : releaseDir);

  const macAhead = macBuild && !macBuild.here && takeAhead("mac", macDir);
  if (macBuild && !macAhead) {
    rmSync(macDir, { recursive: true, force: true });
    const problem = macBuild.here ? macLocal.build() : gh.finishMacBuild(run, { repo, version, revision: macBuild.revision, since: macBuild.since, runId: macBuild.runId, dir: macDir, onBuilt: succeeded("mac"), local: platform === "darwin" ? macLocal : null });
    if (problem) failBuild("mac", `${problem}\nNothing was published${windowsBuild ? "; the Windows build is kept, so running pnpm release again reuses it instead of building it again" : ""}. Fix it, or pass --no-mac to release Windows only.`);
  }
  if (macBuild && !macBuild.here && record.built?.includes("mac")) keepBuild("mac", record.mac, macAhead ? null : macDir);

  if (intelDir) rmSync(intelDir, { recursive: true, force: true });
  if (!intelBuild) return { intel: false, intelLater: false };
  const { revision } = intelBuild;
  const ready = gh.findIntelRun(run, { repo, revision, version });
  if (ready?.conclusion !== "success") {
    console.log("The Intel Mac build is not ready; publishing without waiting for it and adding it afterwards.");
    return { intel: false, intelLater: true };
  }
  const problem = gh.finishIntelBuild(run, { repo, version, revision, runId: ready.databaseId, dir: intelDir });
  if (problem) console.error(`\n! The Intel Mac version is added after publishing: ${problem}`);
  return { intel: !problem, intelLater: Boolean(problem) };
}
