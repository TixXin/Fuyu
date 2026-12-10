import { spawnSync } from "node:child_process";
import { pathToFileURL } from "node:url";
import { idsFromUrl } from "./flaky.mjs";

export const MAX_SHORTAGE_RERUNS = 2;
const NO_RUNNER = /not acquired by Runner/i;
const GATHER = "check";

export const isStarved = (messages = []) => messages.some((message) => NO_RUNNER.test(message));

export function starvedRun(github, failed) {
  let runId = null;
  let starved = false;
  for (const { name, url } of failed) {
    const { run, job } = idsFromUrl(url);
    if (job && isStarved(github.annotations(job))) {
      starved = true;
      runId ??= run;
    } else if (name !== GATHER) {
      return null;
    }
  }
  return starved ? runId : null;
}

export function rerunStarved(github, failed, { log = console.log } = {}) {
  let runId;
  try {
    runId = starvedRun(github, failed);
  } catch {
    return null;
  }
  if (!runId) return null;
  try {
    github.rerunFailed(runId);
  } catch {
    return "pending";
  }
  log(`[wait] GitHub 没排到 Mac 机器，任务被取消，不是代码的问题；已自动重跑 run ${runId} 里没过的任务。`);
  return "rerun";
}

function actions(run, repo) {
  const gh = (args) => run("gh", args, { capture: true, allowFailure: true });
  return {
    failed: (runId) => {
      const jobs = gh(["api", `repos/${repo}/actions/runs/${runId}/jobs`, "-q", "[.jobs[] | select(.conclusion != \"success\" and .conclusion != \"skipped\") | {id, name}]"]);
      if (jobs.status !== 0) return [];
      return JSON.parse(jobs.stdout || "[]").map(({ id, name }) => ({ name, url: `https://github.com/${repo}/actions/runs/${runId}/job/${id}` }));
    },
    annotations: (job) => {
      const listed = gh(["api", `repos/${repo}/check-runs/${job}/annotations`, "-q", "[.[].message]"]);
      return listed.status === 0 ? JSON.parse(listed.stdout || "[]") : [];
    },
    rerunFailed: (id) => {
      const rerun = gh(["run", "rerun", String(id), "--repo", repo, "--failed"]);
      if (rerun.status !== 0) throw new Error(rerun.stderr);
    },
  };
}

export function runStarved(run, repo, runId) {
  const github = actions(run, repo);
  const failed = github.failed(runId);
  try {
    return failed.length > 0 && starvedRun(github, failed) !== null;
  } catch {
    return false;
  }
}

export function runShortage(run, repo, runId) {
  const github = actions(run, repo);
  const failed = github.failed(runId);
  return failed.length > 0 && rerunStarved(github, failed, { log: () => {} }) === "rerun";
}

export function dryRunShortage(run, repo, runId) {
  const github = actions(run, repo);
  const failed = github.failed(runId);
  const asked = [];
  const reasons = failed.map(({ name, url }) => ({ name, url, messages: github.annotations(idsFromUrl(url).job) }));
  const verdict = failed.length > 0 ? rerunStarved({ ...github, rerunFailed: (id) => asked.push(id) }, failed, { log: () => {} }) : null;
  return { rerun: verdict === "rerun", runId: asked[0] ?? null, failed: reasons };
}

if (process.argv[1] && import.meta.url === pathToFileURL(process.argv[1]).href) {
  const [command, runId, ...rest] = process.argv.slice(2);
  const repoFlag = rest.indexOf("--repo");
  const repo = repoFlag >= 0 ? rest[repoFlag + 1] : "TixXin/fuyu";
  if (command !== "dry-run" || !/^\d+$/.test(runId ?? "") || !repo) {
    console.error("usage: node scripts/mq/runnerShortage.mjs dry-run <run id> [--repo owner/name]");
    process.exit(2);
  }
  const run = (cmd, args) => {
    const result = spawnSync(cmd, args, { encoding: "utf8" });
    return { status: result.status, stdout: result.stdout ?? "", stderr: result.stderr ?? "" };
  };
  const { rerun, failed } = dryRunShortage(run, repo, Number(runId));
  for (const { name, url, messages } of failed) console.log(`  ${name}: ${url}\n    ${messages.length ? messages.join("\n    ") : "(no annotations)"}`);
  console.log(rerun
    ? `✓ run ${runId} only failed for want of a runner: pnpm release and mq:wait would rerun it (dry run, nothing was rerun).`
    : `✗ run ${runId} ${failed.length ? "failed for another reason: it would be reported as a failure" : "has no failed jobs: there is nothing to rerun"} (dry run).`);
  process.exit(rerun ? 0 : 1);
}
