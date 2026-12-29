import { spawnSync } from "node:child_process";
import { existsSync, mkdirSync, readdirSync, statSync } from "node:fs";
import { join } from "node:path";
import { runShortage } from "../mq/runnerShortage.mjs";
import { checkCiRun, ciRunTitle, downloadArtifact, fetchArtifactZip } from "./ci-artifact.mjs";
import { signatureFileProblem } from "./signed-version.mjs";
import { commandLine } from "./command-line.mjs";
import { dispatchedRun, sleep, watchRun } from "./smoke-test.mjs";
import { clockText, releaseClock, sizeText } from "./timing.mjs";

export const SHORTAGE_LIMIT_MS = 90 * 60_000;
export const GIVE_UP_ENV = "FUYU_RELEASE_GIVE_UP_AT";

export function giveUpAt(env = process.env) {
  const at = Number(env[GIVE_UP_ENV]);
  return Number.isFinite(at) && at > 0 ? at : null;
}

export function signerArgs(env, file, version) {
  if (!version) throw new Error(`no version to bind the signature of ${file} to`);
  const key = env.TAURI_SIGNING_PRIVATE_KEY ?? "";
  const fromFile = key && existsSync(key);
  const childEnv = { ...env };
  if (fromFile) delete childEnv.TAURI_SIGNING_PRIVATE_KEY;
  return { args: ["tauri", "signer", "sign", ...(fromFile ? ["-f", key] : []), "--app-version", version, file], env: childEnv };
}

export function signUpdate(file, version, spawn = spawnSync) {
  const { args, env } = signerArgs(process.env, file, version);
  const windows = process.platform === "win32";
  const result = spawn(windows ? commandLine("pnpm", args) : "pnpm", windows ? [] : args, { stdio: "inherit", shell: windows, windowsHide: true, env });
  if (result.status !== 0) return false;
  const problem = signatureFileProblem(`${file}.sig`, version);
  if (problem) console.error(`  ${problem}`);
  return !problem;
}

export function startCiBuild(run, { workflow, repo, revision, version, inputs = {} }) {
  const since = Date.now();
  const started = run("gh", [
    "workflow", "run", workflow, "--repo", repo, "--ref", "main",
    "-f", `revision=${revision}`, "-f", `version=${version}`,
    ...Object.entries(inputs).flatMap(([key, value]) => ["-f", `${key}=${value}`]),
  ], { capture: true, allowFailure: true });
  if (started.status !== 0) return { problem: `could not start ${workflow}: ${started.stderr.trim()}` };
  return { since };
}

export function findCiRun(run, { workflow, repo, since, title }) {
  for (let attempt = 0; attempt < 12; attempt += 1) {
    sleep(5000);
    const listed = run("gh", ["run", "list", "--repo", repo, "--workflow", workflow, "--limit", "20", "--json", "databaseId,createdAt,event,url,displayTitle"], { capture: true, allowFailure: true });
    const found = listed.status === 0 ? dispatchedRun(JSON.parse(listed.stdout || "[]"), since, title) : null;
    if (found) return found;
  }
  return null;
}

export function dirBytes(dir) {
  if (!existsSync(dir)) return 0;
  let total = 0;
  for (const entry of readdirSync(dir, { withFileTypes: true, recursive: true })) {
    if (entry.isFile()) total += statSync(join(entry.parentPath ?? entry.path, entry.name)).size;
  }
  return total;
}

export function downloadCiBuild(run, { workflow, label, repo, artifact, since, runId, revision, version, dir, clock = releaseClock, wait = sleep, now = Date.now, onBuilt = null, shortage = runShortage, limit = SHORTAGE_LIMIT_MS, until = giveUpAt(), fetchZip = fetchArtifactZip, arch }) {
  let found = runId ? { databaseId: runId, url: `https://github.com/${repo}/actions/runs/${runId}` } : null;
  if (!found) {
    try {
      found = findCiRun(run, { workflow, repo, since, title: ciRunTitle(workflow, version, revision, arch) });
    } catch (error) {
      return error.message;
    }
  }
  if (!found) return `${workflow} was started but its run did not show up within a minute`;
  console.log(`${clock.stamp()} ${label} build running: ${found.url}`);
  const deadline = until ?? now() + limit;
  for (let reruns = 0; !watchRun(run, { repo, id: found.databaseId, interval: 20 }); reruns += 1) {
    const left = deadline - now();
    if (left <= 0) return `the ${label} build did not succeed in time${reruns > 0 ? ` (GitHub cancelled it ${reruns} time${reruns > 1 ? "s" : ""} for want of a runner)` : ""}: ${found.url}`;
    if (!shortage(run, repo, found.databaseId)) return `the ${label} build failed: ${found.url}`;
    console.log(`${clock.stamp()} GitHub had no ${label} runner free and cancelled the build; rerunning it (gives up in ${clockText(left)}): ${found.url}`);
    wait(15000);
  }
  clock.done(`${label} build`, `The ${label} build finished on GitHub Actions.`);
  const mismatch = checkCiRun(run, { repo, id: found.databaseId, workflow, revision, version, arch });
  if (mismatch) return `refusing to sign the ${label} build, the run is not the one this release started (${mismatch}): ${found.url}`;
  onBuilt?.(found);
  mkdirSync(dir, { recursive: true });
  const before = dirBytes(dir);
  const started = now();
  const problem = downloadArtifact(run, { repo, id: found.databaseId, artifact, dir, fetchZip, wait });
  if (problem) return `could not download the ${label} build: ${problem}`;
  clock.done(`${label} download`, `Downloaded the ${label} build, its SHA-256 matches what GitHub recorded: ${sizeText(dirBytes(dir) - before, now() - started)}.`);
  return null;
}
