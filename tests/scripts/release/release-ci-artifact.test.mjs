import assert from "node:assert/strict";
import { existsSync, mkdtempSync, readFileSync, rmSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import test from "node:test";
import { checkCiRun, ciRunMismatch, ciRunTitle, unpackArtifact } from "../../../scripts/release/ci-artifact.mjs";
import { downloadCiBuild } from "../../../scripts/release/ci-build.mjs";
import { dispatchedRun } from "../../../scripts/release/smoke-test.mjs";
import { createClock } from "../../../scripts/release/timing.mjs";
import { goodView, LOGIN, REVISION, withCiRun, zipOf } from "./fakeCiRun.mjs";

const WORKFLOW = "release-windows.yml";
const VERSION = "0.4.0-beta.2";
const OTHER = "fedcba9876543210fedcba9876543210fedcba98";
const expected = { repo: "o/r", workflow: WORKFLOW, title: ciRunTitle(WORKFLOW, VERSION, REVISION), login: LOGIN };
const watched = (_command, args) => ({ status: 0, stdout: args[1] === "view" ? JSON.stringify({ status: "completed", conclusion: "success" }) : "", stderr: "" });

function build(dir, options = {}) {
  const ci = withCiRun(watched, { id: 7, workflow: WORKFLOW, version: VERSION, artifact: "fuyu-windows", files: { "fuyu.exe": "exe", "bundle/nsis/setup.exe": "installer" }, ...options });
  const built = [];
  const problem = downloadCiBuild(ci.run, { workflow: WORKFLOW, label: "Windows", repo: "o/r", artifact: "fuyu-windows", runId: 7, revision: options.revision ?? REVISION, version: VERSION, dir, clock: createClock({ log: () => {} }), wait: () => {}, onBuilt: (found) => built.push(found.databaseId), fetchZip: ci.fetchZip });
  return { problem, built, calls: ci.calls };
}

test("a run is only accepted when GitHub says it is this workflow, from main, for this commit and version, started by this machine's gh account", () => {
  const view = goodView({ repo: "o/r", id: 7, workflow: WORKFLOW, version: VERSION });
  assert.equal(ciRunMismatch(view, expected), null);
  assert.match(ciRunMismatch({ ...view, path: ".github/workflows/evil.yml" }, expected), /ran \.github\/workflows\/evil\.yml/);
  assert.match(ciRunMismatch({ ...view, event: "push" }, expected), /started by push/);
  assert.match(ciRunMismatch({ ...view, head_branch: "feature" }, expected), /from feature, not main/);
  assert.match(ciRunMismatch({ ...view, head_repository: { full_name: "fork/r" } }, expected), /ran in fork\/r/);
  assert.match(ciRunMismatch({ ...view, display_title: ciRunTitle(WORKFLOW, VERSION, OTHER) }, expected), /another commit or version/);
  assert.match(ciRunMismatch({ ...view, display_title: ciRunTitle(WORKFLOW, "0.4.0-beta.1", REVISION) }, expected), /another commit or version/);
  assert.match(ciRunMismatch({ ...view, triggering_actor: { login: "someone" } }, expected), /someone started it/);
  assert.match(ciRunMismatch({ ...view, conclusion: "failure" }, expected), /has not succeeded/);
  assert.equal(ciRunMismatch({ ...view, repository: { full_name: "O/R" }, head_repository: { full_name: "O/R" } }, expected), null, "GitHub may spell the owner with other capitals");
});

test("the workflow file of the run must be on main, and the commit must be a full id", () => {
  const good = withCiRun(watched, { id: 7, workflow: WORKFLOW, version: VERSION, artifact: "a" });
  assert.equal(checkCiRun(good.run, { repo: "o/r", id: 7, workflow: WORKFLOW, revision: REVISION, version: VERSION }), null);
  const diverged = withCiRun(watched, { id: 7, workflow: WORKFLOW, version: VERSION, artifact: "a", compare: "diverged" });
  assert.match(checkCiRun(diverged.run, { repo: "o/r", id: 7, workflow: WORKFLOW, revision: REVISION, version: VERSION }), /not on main/);
  assert.match(checkCiRun(good.run, { repo: "o/r", id: 7, workflow: WORKFLOW, revision: "abc1234", version: VERSION }), /not a full commit id/);
});

function largeCompare(status) {
  const ci = withCiRun(watched, { id: 7, workflow: WORKFLOW, version: VERSION, artifact: "a" });
  const full = JSON.stringify({ files: [{ patch: "x".repeat(1024 * 1024) }], status });
  return (command, args, options) => {
    if (command !== "gh" || !args[1]?.includes("/compare/")) return ci.run(command, args, options);
    const filter = args[args.indexOf("--jq") + 1];
    if (args.includes("--jq") && filter === "{status}") return { status: 0, stdout: JSON.stringify({ status }), stderr: "" };
    return { status: null, stdout: full.slice(0, 1024 * 1024), stderr: "" };
  };
}

test("a comparison with more than 1 MB of diffs is still answered", () => {
  for (const status of ["ahead", "identical"]) {
    assert.equal(checkCiRun(largeCompare(status), { repo: "o/r", id: 7, workflow: WORKFLOW, revision: REVISION, version: VERSION }), null, status);
  }
});

test("a workflow file that is not on main is refused however large the comparison is", () => {
  for (const status of ["diverged", "behind", undefined]) {
    assert.match(checkCiRun(largeCompare(status), { repo: "o/r", id: 7, workflow: WORKFLOW, revision: REVISION, version: VERSION }), /not on main/, String(status));
  }
});

test("of two runs dispatched in the same minute, the release claims the one whose title names its commit", () => {
  const since = Date.parse("2026-12-21T10:00:00Z");
  const runs = [
    { databaseId: 2, event: "workflow_dispatch", createdAt: "2026-12-21T10:00:20Z", displayTitle: ciRunTitle(WORKFLOW, VERSION, OTHER) },
    { databaseId: 1, event: "workflow_dispatch", createdAt: "2026-12-21T10:00:10Z", displayTitle: ciRunTitle(WORKFLOW, VERSION, REVISION) },
  ];
  assert.equal(dispatchedRun(runs, since, ciRunTitle(WORKFLOW, VERSION, REVISION)).databaseId, 1);
  assert.equal(dispatchedRun(runs.slice(0, 1), since, ciRunTitle(WORKFLOW, VERSION, REVISION)), null);
});

test("a build whose artifact matches the SHA-256 GitHub recorded is unpacked for signing", () => {
  const dir = mkdtempSync(join(tmpdir(), "fuyu-ci-artifact-"));
  try {
    const { problem, built, calls } = build(dir);
    assert.equal(problem, null);
    assert.deepEqual(built, [7]);
    assert.ok(calls.includes("fetch o/r#99"));
    assert.equal(readFileSync(join(dir, "bundle", "nsis", "setup.exe"), "utf8"), "installer");
  } finally {
    rmSync(dir, { recursive: true, force: true });
  }
});

test("a run that built another commit is never downloaded, signed or kept for a rerun", () => {
  const dir = mkdtempSync(join(tmpdir(), "fuyu-ci-artifact-"));
  try {
    const { problem, built, calls } = build(dir, { view: { display_title: ciRunTitle(WORKFLOW, VERSION, OTHER) } });
    assert.match(problem, /^refusing to sign the Windows build, the run is not the one this release started/);
    assert.deepEqual(built, []);
    assert.equal(calls.some((call) => call.startsWith("fetch")), false);
    assert.equal(existsSync(join(dir, "fuyu.exe")), false);
  } finally {
    rmSync(dir, { recursive: true, force: true });
  }
});

test("an artifact that does not match the recorded SHA-256 is not unpacked", () => {
  const dir = mkdtempSync(join(tmpdir(), "fuyu-ci-artifact-"));
  try {
    const { problem } = build(dir, { digest: `sha256:${"0".repeat(64)}` });
    assert.match(problem, /has SHA-256 [0-9a-f]{64}, but GitHub recorded 0{64}/);
    assert.equal(existsSync(join(dir, "fuyu.exe")), false);
  } finally {
    rmSync(dir, { recursive: true, force: true });
  }
});

test("an artifact with a file name that climbs out of the folder writes nothing", () => {
  const dir = mkdtempSync(join(tmpdir(), "fuyu-ci-artifact-"));
  try {
    assert.throws(() => unpackArtifact(zipOf({ "fuyu.exe": "exe", "../outside.exe": "evil" }), join(dir, "in")), /unsafe file name: \.\.\/outside\.exe/);
    assert.equal(existsSync(join(dir, "outside.exe")), false);
    assert.equal(existsSync(join(dir, "in", "fuyu.exe")), false);
  } finally {
    rmSync(dir, { recursive: true, force: true });
  }
});

function workflowFields(file) {
  const lines = readFileSync(join(".github", "workflows", file), "utf8").replace(/\r\n/g, "\n").split("\n");
  const top = Object.fromEntries(lines.filter((line) => /^[a-z-]+:\s*\S/.test(line)).map((line) => [line.slice(0, line.indexOf(":")), line.slice(line.indexOf(":") + 1).trim()]));
  const uses = lines.map((line) => /^\s*(?:-\s+)?uses:\s*(\S+)/.exec(line)?.[1]).filter(Boolean);
  return { top, uses };
}

test("the build workflows title each run with the version and commit the release checks for", () => {
  for (const workflow of ["release-windows.yml", "release-macos.yml"]) {
    const runName = workflowFields(workflow).top["run-name"] ?? "";
    for (const arch of workflow === "release-macos.yml" ? ["aarch64", "x64"] : ["aarch64"]) {
      const rendered = runName
        .replaceAll("${{ inputs.version }}", VERSION)
        .replaceAll("${{ inputs.revision }}", REVISION)
        .replaceAll("${{ inputs.arch == 'x64' && ' (Intel)' || '' }}", arch === "x64" ? " (Intel)" : "");
      assert.equal(rendered, ciRunTitle(workflow, VERSION, REVISION, arch), `${workflow} ${arch}`);
    }
  }
});

test("every action in the release workflows is pinned to a full commit", () => {
  for (const workflow of ["release-windows.yml", "release-macos.yml", "release-smoke.yml", "release-windows-dry-run.yml"]) {
    const { uses } = workflowFields(workflow);
    assert.ok(uses.length > 0, workflow);
    for (const action of uses) assert.match(action, /^[\w.-]+\/[\w.-]+@[0-9a-f]{40}$/, `${workflow}: ${action}`);
  }
});
