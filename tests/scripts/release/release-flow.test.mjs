import assert from "node:assert/strict";
import { mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import test from "node:test";
import { finishBuilds, startBuilds } from "../../../scripts/release/builds.mjs";
import { finishMacBuild } from "../../../scripts/release/mac-build.mjs";
import { readPrebuild } from "../../../scripts/release/prebuild.mjs";

const NO_RUNNER = "The job was not acquired by Runner of type hosted even after multiple attempts";
const VERSION = "1.2.3-beta.4";
const WINDOWS_RUN = 7;
const MAC_RUN = 8;
const MAC_OPTIONS = { withMac: true, macHere: false, local: false, windowsRemote: false, usePrebuild: true, platform: "darwin" };

function fakeGitHub() {
  const calls = [];
  const run = (command, args) => {
    calls.push(`${command} ${args.join(" ")}`);
    const reply = (stdout, status = 0) => ({ status, stdout, stderr: "" });
    if (command === "git") {
      if (args[0] === "branch") return reply("  origin/main\n");
      return reply(args[1] === "HEAD^{tree}" ? "tree1\n" : "abc12345\n");
    }
    if (args[0] === "run" && args[1] === "watch") return reply("", Number(args[2]) === MAC_RUN ? 1 : 0);
    if (args[0] === "run" && args[1] === "view") return reply(JSON.stringify({ status: "completed", conclusion: "cancelled" }));
    if (args[1] === `repos/o/r/actions/runs/${MAC_RUN}/jobs`) return reply(JSON.stringify([{ id: 1, name: "build" }]));
    if (args[1] === "repos/o/r/check-runs/1/annotations") return reply(JSON.stringify([NO_RUNNER]));
    return reply("");
  };
  return { run, calls };
}

function windowsOnGitHub(finished) {
  return (_run, { runId, releaseDir, onBuilt }) => {
    finished.push(runId);
    onBuilt({ databaseId: runId });
    mkdirSync(join(releaseDir, "bundle", "nsis"), { recursive: true });
    writeFileSync(join(releaseDir, "bundle", "nsis", `Fuyu_${VERSION}_x64-setup.exe`), "signed windows installer");
    writeFileSync(join(releaseDir, "fuyu.exe"), "windows exe");
    return null;
  };
}

function macHere(dir, outcome) {
  const built = [];
  return {
    built,
    problem: () => null,
    build: () => {
      built.push(dir);
      if (outcome) return outcome;
      mkdirSync(dir, { recursive: true });
      writeFileSync(join(dir, `Fuyu_${VERSION}_aarch64.dmg`), "dmg built here");
      return null;
    },
  };
}

async function captured(action) {
  const lines = [];
  const { log, error } = console;
  console.log = (...parts) => lines.push(parts.join(" "));
  console.error = (...parts) => lines.push(parts.join(" "));
  try {
    return { result: await action(), lines };
  } catch (thrown) {
    return { thrown, lines };
  } finally {
    Object.assign(console, { log, error });
  }
}

function release(root, { run, gh, macLocal, options = MAC_OPTIONS }) {
  const paths = { prebuild: join(root, "prebuild.json"), prefetch: join(root, "prebuilt") };
  const dirs = { releaseDir: join(root, "release"), macDir: join(root, "release", "macos") };
  const fail = (message) => {
    throw new Error(message);
  };
  const context = { run, fail, version: VERSION, repo: "o/r", options, macLocal, paths, gh };
  return captured(async () => finishBuilds(startBuilds(context), { ...context, dirs, buildLocally: async () => assert.fail("Windows is not built locally here") }));
}

function withPrebuild(root) {
  writeFileSync(join(root, "prebuild.json"), JSON.stringify({ version: VERSION, revision: "abc12345", tree: "tree1", at: "2026-12-10T15:50:00Z", windows: WINDOWS_RUN, mac: MAC_RUN }));
}

test("GitHub cancelling the Mac build for want of a runner hands it to this Mac, and the Windows build is kept for a rerun", async () => {
  const root = mkdtempSync(join(tmpdir(), "fuyu-release-flow-"));
  try {
    withPrebuild(root);
    const { run, calls } = fakeGitHub();
    const finished = [];
    const macLocal = macHere(join(root, "release", "macos"));
    const gh = { finishMacBuild, finishWindowsBuild: windowsOnGitHub(finished), readyPrefetch: async () => {}, startMacBuild: () => assert.fail("the prebuild's Mac run is used"), startWindowsBuild: () => assert.fail("the prebuild's Windows run is used") };
    const { thrown, lines } = await release(root, { run, gh, macLocal });
    assert.equal(thrown, undefined);
    assert.deepEqual(finished, [WINDOWS_RUN]);
    assert.equal(macLocal.built.length, 1, "the Mac version is built here once");
    assert.ok(lines.some((line) => line.includes("building the Mac version on this machine instead")));
    assert.ok(!calls.some((call) => call.startsWith("gh run rerun")), "a build handed to this Mac is not rerun on GitHub as well");
    assert.equal(readFileSync(join(root, "release", "macos", `Fuyu_${VERSION}_aarch64.dmg`), "utf8"), "dmg built here");
    const kept = readPrebuild(join(root, "prebuild.json"));
    assert.deepEqual(kept.built, ["windows"]);
    assert.equal(readFileSync(join(root, "prebuilt", String(WINDOWS_RUN), "windows", "fuyu.exe"), "utf8"), "windows exe");
  } finally {
    rmSync(root, { recursive: true, force: true });
  }
});

test("when this Mac cannot build it either, the release stops, and the rerun reuses the Windows build and starts the Mac build afresh", async () => {
  const root = mkdtempSync(join(tmpdir(), "fuyu-release-flow-"));
  try {
    withPrebuild(root);
    const first = fakeGitHub();
    const finished = [];
    const failing = macHere(join(root, "release", "macos"), "the macOS build on this machine failed");
    const gh = { finishMacBuild, finishWindowsBuild: windowsOnGitHub(finished), readyPrefetch: async () => {}, startMacBuild: () => assert.fail("the prebuild's Mac run is used"), startWindowsBuild: () => assert.fail("the prebuild's Windows run is used") };
    const stopped = await release(root, { run: first.run, gh, macLocal: failing });
    assert.match(stopped.thrown?.message ?? "", /the macOS build on this machine failed\nNothing was published; the Windows build is kept/);
    const afterFirst = readPrebuild(join(root, "prebuild.json"));
    assert.deepEqual(afterFirst.built, ["windows"]);
    assert.equal(afterFirst.mac, undefined, "the Mac run that never succeeded is dropped, so the rerun does not watch it again");

    rmSync(join(root, "release"), { recursive: true, force: true });
    const second = fakeGitHub();
    const macStarts = [];
    const macFinishes = [];
    const rerunGh = {
      readyPrefetch: async () => {},
      finishWindowsBuild: () => assert.fail("the Windows build that already succeeded is not downloaded or built again"),
      startWindowsBuild: () => assert.fail("Windows is not started again"),
      startMacBuild: (_run, { revision, version }) => {
        macStarts.push({ revision, version });
        return { since: 1 };
      },
      finishMacBuild: (_run, { since, runId, dir }) => {
        macFinishes.push({ since, runId });
        mkdirSync(dir, { recursive: true });
        writeFileSync(join(dir, `Fuyu_${VERSION}_aarch64.dmg`), "dmg from GitHub");
        return null;
      },
    };
    const rerun = await release(root, { run: second.run, gh: rerunGh, macLocal: macHere(join(root, "release", "macos")) });
    assert.equal(rerun.thrown, undefined);
    assert.ok(rerun.lines.some((line) => line.startsWith("Reusing the Windows build that already succeeded")));
    assert.ok(rerun.lines.some((line) => line === "Started on GitHub Actions: macOS build."));
    assert.deepEqual(macStarts, [{ revision: "abc12345", version: VERSION }]);
    assert.deepEqual(macFinishes, [{ since: 1, runId: undefined }]);
    assert.equal(readFileSync(join(root, "release", "fuyu.exe"), "utf8"), "windows exe");
    assert.equal(readFileSync(join(root, "release", "bundle", "nsis", `Fuyu_${VERSION}_x64-setup.exe`), "utf8"), "signed windows installer");
  } finally {
    rmSync(root, { recursive: true, force: true });
  }
});

test("off a Mac the cancelled Mac build is not handed over: it fails like before and Windows is still kept", async () => {
  const root = mkdtempSync(join(tmpdir(), "fuyu-release-flow-"));
  const giveUp = process.env.FUYU_RELEASE_GIVE_UP_AT;
  process.env.FUYU_RELEASE_GIVE_UP_AT = "1";
  try {
    withPrebuild(root);
    const { run } = fakeGitHub();
    const macLocal = macHere(join(root, "release", "macos"));
    const gh = { finishMacBuild, finishWindowsBuild: windowsOnGitHub([]), readyPrefetch: async () => {}, startMacBuild: () => assert.fail(), startWindowsBuild: () => assert.fail() };
    const { thrown } = await release(root, { run, gh, macLocal, options: { ...MAC_OPTIONS, platform: "win32" } });
    assert.match(thrown?.message ?? "", /the macOS build did not succeed in time/);
    assert.deepEqual(macLocal.built, [], "only a Mac builds the Mac version itself");
    assert.deepEqual(readPrebuild(join(root, "prebuild.json")).built, ["windows"]);
  } finally {
    if (giveUp === undefined) delete process.env.FUYU_RELEASE_GIVE_UP_AT;
    else process.env.FUYU_RELEASE_GIVE_UP_AT = giveUp;
    rmSync(root, { recursive: true, force: true });
  }
});
