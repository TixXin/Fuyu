import { execFileSync } from "node:child_process";
import { machineSlug } from "../machine-name.mjs";
import { skeletonBody, writtenBody } from "./prBody.mjs";

function gh(args, input = null) {
  const stdin = input === null ? "ignore" : "pipe";
  return execFileSync("gh", args, { encoding: "utf8", input: input ?? undefined, stdio: [stdin, "pipe", "pipe"], windowsHide: true }).trim();
}

function firstPr(out) {
  return out && out !== "null" ? JSON.parse(out) : null;
}

export const github = {
  login: () => gh(["api", "user", "-q", ".login"]),
  findPr: (head, state = "open") => firstPr(gh(["pr", "list", "--head", head, "--state", state, "--json", "number,url,state,isDraft,headRefOid", "-q", ".[0]"])),
  createPr: ({ head, base, title, body, draft = false }) => {
    const args = ["pr", "create", "--head", head, "--base", base, "--title", title, "--body-file", "-"];
    if (draft) args.push("--draft");
    const url = gh(args, body).split("\n").pop();
    return { number: Number(url.match(/\/pull\/(\d+)/)?.[1]), url, isDraft: Boolean(draft) };
  },
  readyPr: (number) => gh(["pr", "ready", String(number)]),
  editPr: ({ number, title, body }) => gh(["pr", "edit", String(number), "--title", title, "--body-file", "-"], body),
  autoMerge: (number) => gh(["pr", "merge", String(number), "--auto", "--merge"]),
  view: (number) => JSON.parse(gh(["pr", "view", String(number), "--json", "state,mergeStateStatus,mergeCommit,url,statusCheckRollup"])),
  updateBranch: (number) => gh(["pr", "update-branch", String(number)]),
  openPrs: () => JSON.parse(gh(["pr", "list", "--state", "open", "--limit", "100", "--json", "number,url,isDraft,autoMergeRequest,mergeable,headRefOid,statusCheckRollup"])),
  mainSha: (branch) => gh(["api", `repos/{owner}/{repo}/commits/${branch}`, "-q", ".sha"]),
  behindBy: (baseSha, headSha) => Number(gh(["api", `repos/{owner}/{repo}/compare/${baseSha}...${headSha}`, "-q", ".behind_by"])),
  openPrHeads: () => JSON.parse(gh(["pr", "list", "--state", "open", "--limit", "100", "--json", "number,url,headRefName,headRefOid"])),
  closePr: (number, comment) => gh(["pr", "close", String(number), "--delete-branch", "--comment", comment]),
  prBody: (number) => gh(["pr", "view", String(number), "--json", "body", "-q", ".body"]),
  setBody: (number, body) => gh(["pr", "edit", String(number), "--body-file", "-"], body),
  runs: (branch) => JSON.parse(gh(["run", "list", "--branch", branch, "--limit", "20", "--json", "databaseId,headSha,status,conclusion,url"])),
  runJobs: (runId) => JSON.parse(gh(["run", "view", String(runId), "--json", "jobs", "-q", "[.jobs[] | {name, status, conclusion}]"])),
  ciRuns: (limit) => JSON.parse(gh(["run", "list", "--workflow", "ci.yml", "--limit", String(limit), "--json", "databaseId,headBranch,conclusion,attempt,url"])),
  attemptJobs: (runId, attempt) => JSON.parse(gh(["api", `repos/{owner}/{repo}/actions/runs/${runId}/attempts/${attempt}/jobs`, "-q", "[.jobs[] | {id, name, conclusion}]"])),
  jobLog: (jobId) => gh(["run", "view", "--job", String(jobId), "--log"]),
  annotations: (jobId) => JSON.parse(gh(["api", `repos/{owner}/{repo}/check-runs/${jobId}/annotations`, "-q", "[.[].message]"]) || "[]"),
  rerunFailed: (runId) => gh(["run", "rerun", String(runId), "--failed"]),
};

function slug(text) {
  return text.toLowerCase().replace(/[^a-z0-9.-]+/g, "-").replace(/^-+|-+$/g, "");
}

export function landBranchName(login, host, branch) {
  return `land/${login}/${machineSlug(host)}-${slug(branch)}`;
}

export function prText(commits, branch, { title = null, body = null, files = [], closes = [] } = {}) {
  return {
    title: title?.trim() || commits[0].subject,
    body: body?.trim() ? writtenBody(body, branch, closes) : skeletonBody({ commits, files, branch, closes }),
  };
}

const FAILED = new Set(["FAILURE", "TIMED_OUT", "CANCELLED", "ACTION_REQUIRED", "STARTUP_FAILURE", "ERROR"]);

const NETWORK = /\bEOF\b|timed? ?out|connection (reset|refused)|TLS handshake|could not resolve host|no such host|network is unreachable|HTTP 50[234]|ECONNRESET|ETIMEDOUT|ENOTFOUND|EAI_AGAIN/i;

export function isNetworkError(error) {
  return NETWORK.test(`${error?.stderr ?? ""}\n${error?.message ?? ""}`);
}

export function failedChecks(rollup = []) {
  return rollup.filter((check) => FAILED.has(check.conclusion ?? check.state ?? "")).map((check) => ({ name: check.name ?? check.context, url: check.detailsUrl ?? check.targetUrl ?? "" }));
}
