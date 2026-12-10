import assert from "node:assert/strict";
import { mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import test from "node:test";
import { downloadCiBuild, giveUpAt, GIVE_UP_ENV, SHORTAGE_LIMIT_MS } from "../../../scripts/release/ci-build.mjs";
import { matchingPrebuild, readPrebuild, rememberBuild } from "../../../scripts/release/prebuild.mjs";
import { takePrefetched } from "../../../scripts/release/prefetch.mjs";
import { createClock } from "../../../scripts/release/timing.mjs";

const NO_RUNNER = "The job was not acquired by Runner of type hosted even after multiple attempts";
const MINUTE = 60_000;

function starvedGitHub(outcomes) {
  const reruns = [];
  const run = (_command, args) => {
    const key = args.slice(0, 2).join(" ");
    if (key === "run watch") return { status: outcomes.shift() ?? 1, stdout: "", stderr: "" };
    if (key === "run view") return { status: 0, stdout: JSON.stringify({ status: "completed", conclusion: "cancelled" }), stderr: "" };
    if (key === "run rerun") {
      reruns.push(args[2]);
      return { status: 0, stdout: "", stderr: "" };
    }
    if (args[1] === "repos/o/r/actions/runs/8/jobs") return { status: 0, stdout: JSON.stringify([{ id: 1, name: "build" }]), stderr: "" };
    if (args[1] === "repos/o/r/check-runs/1/annotations") return { status: 0, stdout: JSON.stringify([NO_RUNNER]), stderr: "" };
    return { status: 0, stdout: "", stderr: "" };
  };
  return { run, reruns };
}

function quietly(action) {
  const log = console.log;
  console.log = () => {};
  try {
    return action();
  } finally {
    console.log = log;
  }
}

function every16Minutes() {
  let at = 0;
  return () => (at += 16 * MINUTE);
}

test("a Mac build GitHub keeps cancelling for want of a runner is rerun past the old two-rerun cap while time is left", () => {
  const dir = mkdtempSync(join(tmpdir(), "fuyu-resume-"));
  try {
    const { run, reruns } = starvedGitHub([1, 1, 1, 1, 0]);
    const problem = quietly(() => downloadCiBuild(run, { workflow: "w", label: "macOS", repo: "o/r", artifact: "a", runId: 8, dir, clock: createClock({ log: () => {} }), wait: () => {}, now: every16Minutes(), until: null }));
    assert.equal(problem, null);
    assert.equal(reruns.length, 4);
  } finally {
    rmSync(dir, { recursive: true, force: true });
  }
});

test("the release gives up on a starved build only once the total time limit has passed, and says why", () => {
  const dir = mkdtempSync(join(tmpdir(), "fuyu-resume-"));
  try {
    const { run, reruns } = starvedGitHub([]);
    const problem = quietly(() => downloadCiBuild(run, { workflow: "w", label: "macOS", repo: "o/r", artifact: "a", runId: 8, dir, clock: createClock({ log: () => {} }), wait: () => {}, now: every16Minutes(), until: null }));
    assert.equal(SHORTAGE_LIMIT_MS, 90 * MINUTE);
    assert.equal(reruns.length, 5, "reruns at 16, 32, 48, 64 and 80 minutes in, stops at 96");
    assert.match(problem, /^the macOS build did not succeed in time \(GitHub cancelled it 5 times for want of a runner\): https:\/\/github\.com\/o\/r\/actions\/runs\/8$/);
  } finally {
    rmSync(dir, { recursive: true, force: true });
  }
});

test("the release and the downloads it starts share one deadline through the environment", () => {
  assert.equal(giveUpAt({ [GIVE_UP_ENV]: "1700000000000" }), 1_700_000_000_000);
  assert.equal(giveUpAt({ [GIVE_UP_ENV]: "soon" }), null);
  assert.equal(giveUpAt({}), null);
  const dir = mkdtempSync(join(tmpdir(), "fuyu-resume-"));
  try {
    const { run, reruns } = starvedGitHub([]);
    const problem = quietly(() => downloadCiBuild(run, { workflow: "w", label: "macOS", repo: "o/r", artifact: "a", runId: 8, dir, clock: createClock({ log: () => {} }), wait: () => {}, now: () => 5_000, until: 4_000 }));
    assert.deepEqual(reruns, []);
    assert.match(problem, /did not succeed in time: /);
  } finally {
    rmSync(dir, { recursive: true, force: true });
  }
});

test("a Windows build that was downloaded and signed is kept, so the next release takes it instead of building again", () => {
  const root = mkdtempSync(join(tmpdir(), "fuyu-resume-"));
  try {
    const release = join(root, "release");
    mkdirSync(join(release, "bundle", "nsis"), { recursive: true });
    mkdirSync(join(release, "bundle", "msi"), { recursive: true });
    writeFileSync(join(release, "bundle", "nsis", "Fuyu_0.4.0_x64-setup.exe"), "setup");
    writeFileSync(join(release, "bundle", "nsis", "Fuyu_0.4.0_x64-setup.exe.sig"), "sig");
    writeFileSync(join(release, "bundle", "msi", "Fuyu_0.4.0_x64_en-US.msi"), "msi");
    writeFileSync(join(release, "fuyu.exe"), "exe");
    writeFileSync(join(release, "unrelated.txt"), "not part of the Windows build");
    const file = join(root, "prebuild.json");
    const prefetched = join(root, "prebuilt");
    const fresh = { version: "0.4.0", revision: "r1", tree: "t1", at: "2026-12-10T00:00:00Z" };
    const kept = rememberBuild(fresh, "windows", 48591561988, { version: "0.4.0", dir: release, file, root: prefetched });
    assert.deepEqual(readPrebuild(file), kept);
    assert.deepEqual(kept.built, ["windows"]);
    const next = matchingPrebuild(readPrebuild(file), { version: "0.4.0", tree: "t1" });
    assert.equal(next?.windows, 48591561988);
    assert.equal(next.mac, undefined, "the Mac build starts afresh");
    const dest = join(root, "rerun");
    const taken = takePrefetched("windows", { record: next, version: "0.4.0", dest, root: prefetched });
    assert.equal(taken.problem, undefined);
    assert.equal(readFileSync(join(dest, "bundle", "nsis", "Fuyu_0.4.0_x64-setup.exe.sig"), "utf8"), "sig");
    assert.deepEqual(Object.keys(taken.manifest.files).sort(), ["bundle/msi/Fuyu_0.4.0_x64_en-US.msi", "bundle/nsis/Fuyu_0.4.0_x64-setup.exe", "bundle/nsis/Fuyu_0.4.0_x64-setup.exe.sig", "fuyu.exe"]);
    assert.match(takePrefetched("windows", { record: next, version: "0.4.1", dest, root: prefetched }).problem, /another build/);
  } finally {
    rmSync(root, { recursive: true, force: true });
  }
});
