import assert from "node:assert/strict";
import { mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import test from "node:test";
import { downloadCiBuild, giveUpAt, GIVE_UP_ENV, SHORTAGE_LIMIT_MS } from "../../../scripts/release/ci-build.mjs";
import { dropRun, matchingPrebuild, readPrebuild, rememberBuild, reusedRuns } from "../../../scripts/release/prebuild.mjs";
import { takePrefetched } from "../../../scripts/release/prefetch.mjs";
import { createClock } from "../../../scripts/release/timing.mjs";
import { REVISION, withCiRun } from "./fakeCiRun.mjs";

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
    const ci = withCiRun(run, { id: 8, workflow: "release-macos.yml", version: "0.4.0-beta.2", artifact: "a" });
    const problem = quietly(() => downloadCiBuild(ci.run, { workflow: "release-macos.yml", label: "macOS", repo: "o/r", artifact: "a", runId: 8, revision: REVISION, version: "0.4.0-beta.2", dir, clock: createClock({ log: () => {} }), wait: () => {}, now: every16Minutes(), until: null, fetchZip: ci.fetchZip }));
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

test("every build that succeeded is written down as it succeeds, and a rerun reuses it with a line saying so", () => {
  const root = mkdtempSync(join(tmpdir(), "fuyu-resume-"));
  try {
    const file = join(root, "prebuild.json");
    let record = { version: "0.3.17-beta.4", revision: "3a4d61b57aa", tree: "t1", at: "2026-12-10T17:13:00Z" };
    record = rememberBuild(record, "windows", 48591561988, { file });
    record = rememberBuild(record, "mac", 48591562001, { file });
    assert.deepEqual(readPrebuild(file), record);
    assert.deepEqual(record.built, ["windows", "mac"]);
    const again = matchingPrebuild(readPrebuild(file), { version: "0.3.17-beta.4", tree: "t1" });
    const reused = reusedRuns(again, { windows: true, mac: true }, "TixXin/fuyu");
    assert.deepEqual(reused.windows, { runId: 48591561988 });
    assert.deepEqual(reused.mac, { runId: 48591562001 });
    assert.deepEqual(reused.lines, [
      "Reusing the Windows build that already succeeded for v0.3.17-beta.4 with these files, instead of building it again: https://github.com/TixXin/fuyu/actions/runs/48591561988",
      "Reusing the macOS build that already succeeded for v0.3.17-beta.4 with these files, instead of building it again: https://github.com/TixXin/fuyu/actions/runs/48591562001",
      "  (pass --no-prebuild to build again)",
    ]);
  } finally {
    rmSync(root, { recursive: true, force: true });
  }
});

test("a prebuild still running is waited for, a build that failed is dropped so the rerun starts it afresh", () => {
  const root = mkdtempSync(join(tmpdir(), "fuyu-resume-"));
  try {
    const file = join(root, "prebuild.json");
    const prebuild = { version: "0.4.0", revision: "abcdef1234", tree: "t1", windows: 11, mac: 12, built: ["windows"] };
    const both = reusedRuns(prebuild, { windows: true, mac: true }, "o/r");
    assert.match(both.lines[0], /^Reusing the Windows build/);
    assert.equal(both.lines[1], "Using the macOS prebuild started at abcdef12: https://github.com/o/r/actions/runs/12");
    const windowsOnly = reusedRuns(prebuild, { windows: true, mac: false }, "o/r");
    assert.equal(windowsOnly.mac, undefined);
    const dropped = dropRun(prebuild, "mac", { file });
    assert.equal(dropped.mac, undefined);
    assert.deepEqual(dropped.built, ["windows"]);
    assert.equal(reusedRuns(readPrebuild(file), { windows: true, mac: true }, "o/r").mac, undefined);
    assert.equal(matchingPrebuild(dropRun(dropped, "windows", { file }), { version: "0.4.0", tree: "t1" }), null);
    assert.deepEqual(reusedRuns(null, { windows: true, mac: true }, "o/r"), { lines: [] });
  } finally {
    rmSync(root, { recursive: true, force: true });
  }
});
