import assert from "node:assert/strict";
import { existsSync, mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { dirname, join } from "node:path";
import test from "node:test";
import { classifyJob } from "../../../scripts/heavy/resources.mjs";
import { msiNames } from "../../../scripts/release/msi-version.mjs";
import { portableName } from "../../../scripts/release/portable-zip.mjs";
import { RELEASE_USAGE } from "../../../scripts/release/release-args.mjs";
import { createClock } from "../../../scripts/release/timing.mjs";
import { checkWindowsBuild } from "../../../scripts/release/windows-build.mjs";
import { RELEASE_ENV } from "../../../scripts/heavy/releasePass.mjs";
import { buildWindowsRemote, copyBack, remoteArgs, remoteDest, windowsRemoteProblem } from "../../../scripts/release/windows-remote.mjs";

const VERSION = "0.3.18-beta.1";
const CONFIG = { host: "winrel", root: "C:/fuyu-runner", worktrees: 3, fallback: "fail" };
const quietClock = () => createClock({ now: () => 0, log: () => {} });

function windowsOut(dir, version = VERSION) {
  const files = [
    join("bundle", "nsis", `Fuyu_${version}_x64-setup.exe`),
    join("bundle", "msi", `Fuyu${msiNames(version)[0]}`),
    join("bundle", "portable", portableName(version)),
    "fuyu.exe",
  ];
  for (const file of files) {
    mkdirSync(dirname(join(dir, file)), { recursive: true });
    writeFileSync(join(dir, file), `built ${file}`);
  }
  return files;
}

function withDir(action) {
  const dir = mkdtempSync(join(tmpdir(), "fuyu-windows-remote-"));
  try {
    return action(dir);
  } finally {
    rmSync(dir, { recursive: true, force: true });
  }
}

const signing = (path) => {
  writeFileSync(`${path}.sig`, "sig");
  return true;
};

test("--local on a Mac is documented as Windows on the heavy machine and the Mac version here", () => {
  assert.match(RELEASE_USAGE, /--local {16}build on our own machines instead of GitHub Actions/);
  assert.match(RELEASE_USAGE, /on a Mac, Windows on the pnpm heavy Windows machine/);
});

test("a Mac without a heavy Windows machine cannot build Windows locally, other platforms are not asked", () => {
  assert.match(windowsRemoteProblem({ config: null, platform: "darwin" }), /no Windows machine for pnpm heavy/);
  assert.equal(windowsRemoteProblem({ config: CONFIG, platform: "darwin" }), null);
  assert.equal(windowsRemoteProblem({ config: null, platform: "win32" }), null);
});

test("the remote job builds into the heavy machine's out folder and runs in the Rust pool with its build cache", () => {
  const args = remoteArgs(CONFIG, VERSION);
  assert.equal(remoteDest(CONFIG, VERSION), "C:/fuyu-runner/out/release-windows-0.3.18-beta.1");
  assert.deepEqual(args.slice(args.indexOf("--") + 1), ["node", "scripts/release/windows-build.mjs", "remote", VERSION, remoteDest(CONFIG, VERSION)]);
  assert.equal(classifyJob(args.slice(args.indexOf("--") + 1)).pool, "rust");
});

test("a remote build replaces stale installers, comes back and is signed here", () => withDir((dir) => {
  const releaseDir = join(dir, "release");
  const stale = join(releaseDir, "bundle", "nsis", "Fuyu_0.3.17_x64-setup.exe");
  mkdirSync(dirname(stale), { recursive: true });
  writeFileSync(stale, "old");
  const calls = [];
  const lines = [];
  const problem = buildWindowsRemote({
    version: VERSION,
    releaseDir,
    config: CONFIG,
    cwd: dir,
    log: (line) => lines.push(line),
    clock: quietClock(),
    remote: (argv, config, options) => {
      calls.push({ argv, host: config.host, cwd: options.cwd });
      assert.equal(options.env[RELEASE_ENV], "1", "the build goes first in the queue");
      return 0;
    },
    copy: (config, dest, into) => {
      calls.push({ dest });
      windowsOut(into);
      return null;
    },
    check: (into, version, options) => checkWindowsBuild(into, version, { ...options, sign: signing }),
  });
  assert.equal(problem, null);
  assert.equal(existsSync(stale), false);
  assert.deepEqual(calls.map((call) => call.host ?? call.dest), ["winrel", remoteDest(CONFIG, VERSION)]);
  assert.ok(existsSync(join(releaseDir, "bundle", "nsis", `Fuyu_${VERSION}_x64-setup.exe.sig`)));
  assert.match(lines.join("\n"), /Building Windows on winrel instead of GitHub Actions/);
}));

test("a remote build that fails or cannot start stops before copying anything", () => {
  let copied = false;
  const copy = () => {
    copied = true;
    return null;
  };
  const options = { version: VERSION, releaseDir: "/nowhere", config: CONFIG, copy, log: () => {}, clock: quietClock() };
  assert.match(buildWindowsRemote({ ...options, remote: () => null }), /could not reach winrel/);
  assert.match(buildWindowsRemote({ ...options, remote: () => 101 }), /Windows build on winrel failed \(exit 101\)/);
  assert.equal(copied, false);
});

test("copyBack pulls the folder over scp and lays it out like the CI artifact", () => withDir((dir) => {
  const releaseDir = join(dir, "release");
  const dest = remoteDest(CONFIG, VERSION);
  let scpArgs;
  const problem = copyBack(CONFIG, dest, releaseDir, {
    spawn: (command, args) => {
      scpArgs = { command, args };
      windowsOut(join(args.at(-1), "release-windows-0.3.18-beta.1"));
      return { status: 0, stderr: "" };
    },
  });
  assert.equal(problem, null);
  assert.equal(scpArgs.command, "scp");
  assert.ok(scpArgs.args.includes("-r"));
  assert.equal(scpArgs.args.at(-2), `winrel:${dest}`);
  assert.equal(readFileSync(join(releaseDir, "fuyu.exe"), "utf8"), "built fuyu.exe");
  assert.match(copyBack(CONFIG, dest, releaseDir, { spawn: () => ({ status: 1, stderr: "Connection refused" }) }), /could not copy the Windows build back from winrel: Connection refused/);
}));

test("a build that lacks an installer is refused before signing", () => withDir((dir) => {
  windowsOut(dir);
  rmSync(join(dir, "bundle", "nsis"), { recursive: true });
  let signed = false;
  const problem = checkWindowsBuild(dir, VERSION, { clock: quietClock(), sign: () => (signed = true) });
  assert.match(problem, /has no .*x64-setup\.exe/);
  assert.equal(signed, false);
}));
