import { spawnSync } from "node:child_process";
import { createHash } from "node:crypto";
import { mkdirSync, writeFileSync } from "node:fs";
import { dirname, join, posix } from "node:path";
import { readZip } from "../../packages/plugin-manifest/src/zip.mjs";

export const CI_WORKFLOW_NAMES = {
  "release-windows.yml": "Release Windows build",
  "release-macos.yml": "Release macOS build",
  "release-next.yml": "Release Fuyu Next build",
  "release-next-page.yml": "Release Fuyu Next page program build",
};

const FULL_SHA = /^[0-9a-f]{40}$/;
const DIGEST = /^sha256:([0-9a-f]{64})$/;
const MAX_FILES = 1000;
const MAX_UNPACKED = 4 * 1024 ** 3;

export function ciRunTitle(workflow, version, revision, arch = "aarch64") {
  const name = CI_WORKFLOW_NAMES[workflow];
  if (!name) throw new Error(`${workflow} is not a release build workflow`);
  return `${name} ${version} at ${revision}${arch === "x64" ? " (Intel)" : ""}`;
}

function same(a, b) {
  return typeof a === "string" && typeof b === "string" && a.toLowerCase() === b.toLowerCase();
}

export function ciRunMismatch(view, { repo, workflow, title, login }) {
  if (!view || typeof view !== "object") return "GitHub did not describe the run";
  const path = `.github/workflows/${workflow}`;
  if (view.path !== path) return `it ran ${view.path ?? "an unknown workflow"}, not ${path}`;
  if (view.event !== "workflow_dispatch") return `it was started by ${view.event ?? "an unknown event"}, not by pnpm release`;
  if (view.head_branch !== "main") return `it ran the workflow file from ${view.head_branch ?? "an unknown branch"}, not main`;
  if (!same(view.repository?.full_name, repo) || !same(view.head_repository?.full_name, repo)) {
    return `it ran in ${view.head_repository?.full_name ?? "an unknown repository"}, not ${repo}`;
  }
  if (view.display_title !== title) return `its title is "${view.display_title ?? ""}", not "${title}", so it built another commit or version`;
  if (!login || view.triggering_actor?.login !== login) return `${view.triggering_actor?.login ?? "someone else"} started it, not ${login ?? "the gh account on this machine"}`;
  if (view.status !== "completed" || view.conclusion !== "success") return `it has not succeeded (${view.conclusion ?? view.status ?? "unknown"})`;
  return null;
}

function apiJson(run, args) {
  const result = run("gh", ["api", ...args], { capture: true, allowFailure: true });
  if (result.status !== 0) return { problem: (result.stderr || result.stdout || "gh api failed").trim() };
  try {
    return { value: JSON.parse(result.stdout) };
  } catch {
    return { problem: `gh api ${args[0]} did not answer JSON` };
  }
}

export function checkCiRun(run, { repo, id, workflow, revision, version, arch }) {
  if (!FULL_SHA.test(revision ?? "")) return `${revision || "no commit"} is not a full commit id to check the run against`;
  const view = apiJson(run, [`repos/${repo}/actions/runs/${id}`]);
  if (view.problem) return `could not read the run: ${view.problem}`;
  const user = apiJson(run, ["user"]);
  if (user.problem) return `could not tell who is signed in to gh: ${user.problem}`;
  let title;
  try {
    title = ciRunTitle(workflow, version, revision, arch);
  } catch (error) {
    return error.message;
  }
  const mismatch = ciRunMismatch(view.value, { repo, workflow, title, login: user.value?.login });
  if (mismatch) return mismatch;
  const compared = apiJson(run, [`repos/${repo}/compare/${view.value.head_sha}...main`, "--jq", "{status}"]);
  if (compared.problem) return `could not check that its workflow file is on main: ${compared.problem}`;
  if (!["identical", "ahead"].includes(compared.value?.status)) return `its workflow file comes from ${view.value.head_sha}, which is not on main`;
  return null;
}

export function pickArtifact(listing, name) {
  const found = (listing?.artifacts ?? []).filter((artifact) => artifact.name === name);
  if (found.length !== 1) return { problem: found.length ? `the run has ${found.length} artifacts named ${name}` : `the run has no artifact named ${name}` };
  const [artifact] = found;
  if (artifact.expired) return { problem: `the artifact ${name} has expired` };
  const digest = DIGEST.exec(artifact.digest ?? "");
  if (!digest) return { problem: `GitHub recorded no SHA-256 for the artifact ${name}` };
  return { id: artifact.id, sha256: digest[1] };
}

export function fetchArtifactZip(repo, id) {
  const result = spawnSync("gh", ["api", `repos/${repo}/actions/artifacts/${id}/zip`], { maxBuffer: 2 ** 31 - 1, windowsHide: true });
  if (result.status !== 0) throw new Error((result.stderr?.toString() || result.error?.message || "gh api failed").trim());
  return result.stdout;
}

function safePath(name) {
  const clean = posix.normalize(name);
  if (name.includes("\\") || clean.startsWith("/") || /^[A-Za-z]:/.test(clean) || clean.split("/").some((part) => part === ".." || part === "")) {
    throw new Error(`the artifact has an unsafe file name: ${name}`);
  }
  return clean.split("/");
}

export function unpackArtifact(zip, dir) {
  const entries = readZip(zip, { maxFiles: MAX_FILES, maxUnpackedBytes: MAX_UNPACKED });
  const files = entries.map(({ path, data }) => ({ target: join(dir, ...safePath(path)), data }));
  for (const { target, data } of files) {
    mkdirSync(dirname(target), { recursive: true });
    writeFileSync(target, data);
  }
  return files.length;
}

export function downloadArtifact(run, { repo, id, artifact, dir, fetchZip = fetchArtifactZip, wait }) {
  const listing = apiJson(run, [`repos/${repo}/actions/runs/${id}/artifacts?per_page=100`]);
  if (listing.problem) return `could not list the run's artifacts: ${listing.problem}`;
  const picked = pickArtifact(listing.value, artifact);
  if (picked.problem) return picked.problem;
  let zip = null;
  let failure = "";
  for (let attempt = 0; attempt < 3 && !zip; attempt += 1) {
    if (attempt > 0) wait(10000);
    try {
      zip = fetchZip(repo, picked.id);
    } catch (error) {
      failure = error.message;
    }
  }
  if (!zip) return `could not download the artifact ${artifact}: ${failure}`;
  const got = createHash("sha256").update(zip).digest("hex");
  if (got !== picked.sha256) return `the artifact ${artifact} has SHA-256 ${got}, but GitHub recorded ${picked.sha256}`;
  try {
    unpackArtifact(zip, dir);
  } catch (error) {
    return `could not unpack the artifact ${artifact}: ${error.message}`;
  }
  return null;
}
