import assert from "node:assert/strict";
import { spawn, spawnSync } from "node:child_process";
import { existsSync, mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { dirname, join } from "node:path";
import test from "node:test";
import { fileURLToPath, pathToFileURL } from "node:url";
import {
  DEFAULT_PREFETCH_TIMEOUT_MS,
  fetchRunning,
  fileHashes,
  killProcessTree,
  pendingPlatforms,
  prefetch,
  prefetchDir,
  processAlive,
  startPrefetch,
  takePrefetched,
} from "../../../scripts/release/prefetch.mjs";

const PREFETCH_URL = pathToFileURL(fileURLToPath(new URL("../../../scripts/release/prefetch.mjs", import.meta.url))).href;

async function waitUntil(predicate, limitMs = 6000) {
  const deadline = Date.now() + limitMs;
  while (Date.now() < deadline) {
    if (predicate()) return true;
    await new Promise((resolve) => setTimeout(resolve, 40));
  }
  return predicate();
}

const record = { version: "0.3.13-beta.1", windows: 11, mac: 12 };

function put(path, text) {
  mkdirSync(dirname(path), { recursive: true });
  writeFileSync(path, text);
}

function downloaded(root, platform, files, manifest = {}) {
  const base = prefetchDir(record, root);
  mkdirSync(join(base, platform), { recursive: true });
  for (const [name, text] of Object.entries(files)) put(join(base, platform, name), text);
  const entry = { platform, runId: record[platform], version: record.version, files: fileHashes(join(base, platform)), stages: [], ...manifest };
  put(join(base, `${platform}.json`), JSON.stringify(entry));
  return base;
}

test("a build downloaded ahead replaces the old installers in the release folder and keeps everything else", () => {
  const root = mkdtempSync(join(tmpdir(), "fuyu-prefetch-"));
  try {
    downloaded(root, "windows", { "bundle/nsis/Fuyu_0.3.13-beta.1_x64-setup.exe": "new", "bundle/nsis/Fuyu_0.3.13-beta.1_x64-setup.exe.sig": "sig", "fuyu.exe": "exe" });
    const dest = join(root, "release");
    put(join(dest, "bundle", "nsis", "Fuyu_0.3.12_x64-setup.exe"), "old");
    put(join(dest, "beta-channel", "latest.json"), "{}");
    const taken = takePrefetched("windows", { record, version: record.version, dest, root });
    assert.equal(taken.problem, undefined);
    assert.equal(readFileSync(join(dest, "bundle", "nsis", "Fuyu_0.3.13-beta.1_x64-setup.exe.sig"), "utf8"), "sig");
    assert.equal(readFileSync(join(dest, "fuyu.exe"), "utf8"), "exe");
    assert.equal(existsSync(join(dest, "bundle", "nsis", "Fuyu_0.3.12_x64-setup.exe")), false, "an older installer would be uploaded with this version");
    assert.equal(existsSync(join(dest, "beta-channel", "latest.json")), true);
  } finally {
    rmSync(root, { recursive: true, force: true });
  }
});

test("pnpm release downloads again when the files ahead changed, failed or belong to another build", () => {
  const root = mkdtempSync(join(tmpdir(), "fuyu-prefetch-"));
  try {
    const base = downloaded(root, "mac", { "Fuyu_0.3.13-beta.1_aarch64.dmg": "dmg" });
    writeFileSync(join(base, "mac", "Fuyu_0.3.13-beta.1_aarch64.dmg"), "tampered");
    const dest = join(root, "macos");
    put(join(dest, "keep.txt"), "x");
    assert.match(takePrefetched("mac", { record, version: record.version, dest, root }).problem, /no longer matches the SHA-256/);
    assert.equal(existsSync(join(dest, "keep.txt")), true, "a refused download leaves the release folder alone");
    assert.match(takePrefetched("mac", { record: { ...record, mac: 99 }, version: record.version, dest, root }).problem, /nothing was downloaded ahead|another build/);
    assert.match(takePrefetched("mac", { record, version: "0.3.13", dest, root }).problem, /another build/);
    downloaded(root, "windows", {}, { problem: "the Windows build failed: url", files: undefined });
    assert.match(takePrefetched("windows", { record, version: record.version, dest, root }).problem, /download ahead failed: the Windows build failed/);
    assert.deepEqual(pendingPlatforms(record, ["windows", "mac"], { version: record.version, root }), ["windows"], "the mac manifest is fine, its file is checked later");
    assert.deepEqual(pendingPlatforms({ ...record, mac: undefined }, ["mac"], { version: record.version, root }), [], "a prebuild without a mac run has nothing to download");
  } finally {
    rmSync(root, { recursive: true, force: true });
  }
});

test("a background download counts as running only while its process is alive", () => {
  const root = mkdtempSync(join(tmpdir(), "fuyu-prefetch-"));
  try {
    const base = prefetchDir(record, root);
    assert.equal(fetchRunning(base), false);
    put(join(base, "fetch.lock"), JSON.stringify({ pid: process.pid }));
    assert.equal(fetchRunning(base), true);
    const gone = spawnSync(process.execPath, ["-e", "0"]).pid;
    put(join(base, "fetch.lock"), JSON.stringify({ pid: gone }));
    assert.equal(fetchRunning(base), false);
  } finally {
    rmSync(root, { recursive: true, force: true });
  }
});

const FAKE_ONE = `
import { writeFileSync } from "node:fs";
import { join } from "node:path";
const [command, platform, runId, version, base] = process.argv.slice(2);
if (command === "one") {
  const started = Date.now();
  await new Promise((resolve) => setTimeout(resolve, 400));
  writeFileSync(join(base, platform + ".json"), JSON.stringify({ platform, runId: Number(runId), version, started, ended: Date.now() }));
} else {
  writeFileSync(join(process.argv[4], "started-in-background"), process.argv[3]);
}
`;

test("Windows and macOS are downloaded at the same time and the lock goes away afterwards", async () => {
  const root = mkdtempSync(join(tmpdir(), "fuyu-prefetch-"));
  try {
    const script = join(root, "fake-prefetch.mjs");
    writeFileSync(script, FAKE_ONE);
    assert.equal(await prefetch(record, { root, script }), true);
    const base = prefetchDir(record, root);
    const [windows, mac] = ["windows", "mac"].map((platform) => JSON.parse(readFileSync(join(base, `${platform}.json`), "utf8")));
    assert.deepEqual([windows.runId, mac.runId, mac.version], [11, 12, record.version]);
    assert.ok(windows.started < mac.ended && mac.started < windows.ended, "the two downloads overlap instead of running one after the other");
    assert.equal(existsSync(join(base, "fetch.lock")), false);
  } finally {
    rmSync(root, { recursive: true, force: true });
  }
});

test("pnpm release:prebuild clears the last download ahead and starts the next one in the background", async () => {
  const dir = mkdtempSync(join(tmpdir(), "fuyu-prefetch-"));
  const root = join(dir, "prebuilt");
  try {
    const script = join(dir, "fake-prefetch.mjs");
    writeFileSync(script, FAKE_ONE.replace("process.argv[4]", "process.argv[4] + '/' + JSON.parse(process.argv[3]).windows"));
    put(join(root, "7", "windows.json"), "{}");
    const log = startPrefetch(record, { root, script });
    assert.equal(log, join(prefetchDir(record, root), "download.log"));
    assert.equal(existsSync(join(root, "7")), false, "an older download ahead is removed");
    assert.equal(JSON.parse(readFileSync(join(prefetchDir(record, root), "fetch.lock"), "utf8")).pid > 0, true, "pnpm release sees the lock at once");
    const marker = join(prefetchDir(record, root), "started-in-background");
    for (let tries = 0; tries < 100 && !existsSync(marker); tries += 1) await new Promise((resolve) => setTimeout(resolve, 50));
    assert.deepEqual(JSON.parse(readFileSync(marker, "utf8")), record);
  } finally {
    rmSync(dir, { recursive: true, force: true });
  }
});

test("prefetch enforces a total timeout, kills stuck child trees, writes timeout manifests and clears the lock", async () => {
  assert.equal(DEFAULT_PREFETCH_TIMEOUT_MS, 60 * 60_000);
  const root = mkdtempSync(join(tmpdir(), "fuyu-prefetch-timeout-"));
  const spawnedPids = [];
  try {
    const script = join(root, "hang-prefetch.mjs");
    writeFileSync(script, `
import { spawn } from "node:child_process";
import { writeFileSync } from "node:fs";
import { join } from "node:path";
const [, platform, , , base] = process.argv.slice(2);
const grandchild = spawn(process.execPath, ["-e", "setTimeout(() => {}, 60000)"], { stdio: "ignore", windowsHide: true });
writeFileSync(join(base, platform + ".pids.json"), JSON.stringify({ child: process.pid, grandchild: grandchild.pid }));
setTimeout(() => {}, 60000);
`);
    const ok = await prefetch(record, { root, script, timeout: 450, parentPollMs: 50 });
    assert.equal(ok, false);
    const base = prefetchDir(record, root);
    assert.equal(existsSync(join(base, "fetch.lock")), false);
    for (const platform of ["windows", "mac"]) {
      const manifest = JSON.parse(readFileSync(join(base, `${platform}.json`), "utf8"));
      assert.match(manifest.problem, /timed out/);
      const pidsFile = join(base, `${platform}.pids.json`);
      if (existsSync(pidsFile)) {
        const pids = JSON.parse(readFileSync(pidsFile, "utf8"));
        spawnedPids.push(pids.child, pids.grandchild);
        assert.equal(await waitUntil(() => !processAlive(pids.child) && !processAlive(pids.grandchild)), true);
      }
    }
  } finally {
    for (const pid of spawnedPids) killProcessTree(pid);
    rmSync(root, { recursive: true, force: true });
  }
});

test("prefetch stops its child workers and clears the lock when its parent process exits", async () => {
  const root = mkdtempSync(join(tmpdir(), "fuyu-prefetch-parent-"));
  const trackedPids = [];
  try {
    const fakeParent = spawn(process.execPath, ["-e", "setTimeout(() => {}, 60000)"], { stdio: "ignore", windowsHide: true });
    trackedPids.push(fakeParent.pid);
    const script = join(root, "hang-worker.mjs");
    writeFileSync(script, `
import { writeFileSync } from "node:fs";
import { join } from "node:path";
const [, platform, , , base] = process.argv.slice(2);
writeFileSync(join(base, platform + ".pid"), String(process.pid));
setTimeout(() => {}, 60000);
`);
    const base = prefetchDir(record, root);
    const pending = prefetch(record, { root, script, platforms: ["windows"], timeout: 60_000, parentPid: fakeParent.pid, parentPollMs: 50 });
    const pidFile = join(base, "windows.pid");
    assert.equal(await waitUntil(() => existsSync(pidFile)), true);
    const workerPid = Number(readFileSync(pidFile, "utf8"));
    trackedPids.push(workerPid);
    killProcessTree(fakeParent.pid);
    assert.equal(await pending, false);
    assert.equal(await waitUntil(() => !processAlive(workerPid)), true);
    assert.equal(existsSync(join(base, "fetch.lock")), false);
    const manifest = JSON.parse(readFileSync(join(base, "windows.json"), "utf8"));
    assert.match(manifest.problem, /parent process .* exited/);
  } finally {
    for (const pid of trackedPids) killProcessTree(pid);
    rmSync(root, { recursive: true, force: true });
  }
});

test("startExitGuard terminates a worker blocked in spawnSync when parent exits or timeout expires", async () => {
  const dir = mkdtempSync(join(tmpdir(), "fuyu-prefetch-guard-"));
  const trackedPids = [];
  try {
    const runner = join(dir, "blocked-worker.mjs");
    writeFileSync(runner, `
import { spawn, spawnSync } from "node:child_process";
import { existsSync } from "node:fs";
import { startExitGuard } from ${JSON.stringify(PREFETCH_URL)};
const [pidFile, timeoutMs, parentPid] = process.argv.slice(2);
const childScript = "const fs = require('node:fs'); fs.writeFileSync(" + JSON.stringify(pidFile + ".part") + ", String(process.pid)); fs.renameSync(" + JSON.stringify(pidFile + ".part") + ", " + JSON.stringify(pidFile) + "); setTimeout(() => {}, 60000);";
spawn(process.execPath, ["-e", childScript], { stdio: "ignore", windowsHide: true });
while (!existsSync(pidFile)) await new Promise((resolve) => setTimeout(resolve, 10));
startExitGuard({ timeoutMs: Number(timeoutMs), parentPid: Number(parentPid), pollMs: 40 });
spawnSync(process.execPath, ["-e", "setTimeout(() => {}, 60000)"], { stdio: "ignore", windowsHide: true });
`);

    const fakeParent = spawn(process.execPath, ["-e", "setTimeout(() => {}, 60000)"], { stdio: "ignore", windowsHide: true });
    trackedPids.push(fakeParent.pid);
    const parentGrandchildPidFile = join(dir, "grandchild-parent.pid");
    const workerByParent = spawn(process.execPath, [runner, parentGrandchildPidFile, "60000", String(fakeParent.pid)], {
      stdio: "ignore",
      windowsHide: true,
      detached: process.platform !== "win32",
    });
    trackedPids.push(workerByParent.pid);
    assert.equal(await waitUntil(() => existsSync(parentGrandchildPidFile)), true);
    const parentGrandchildPid = Number(readFileSync(parentGrandchildPidFile, "utf8"));
    trackedPids.push(parentGrandchildPid);
    killProcessTree(fakeParent.pid);
    assert.equal(await waitUntil(() => !processAlive(workerByParent.pid) && !processAlive(parentGrandchildPid)), true);

    const timeoutGrandchildPidFile = join(dir, "grandchild-timeout.pid");
    const workerByTimeout = spawn(process.execPath, [runner, timeoutGrandchildPidFile, "400", "0"], {
      stdio: "ignore",
      windowsHide: true,
      detached: process.platform !== "win32",
    });
    trackedPids.push(workerByTimeout.pid);
    assert.equal(await waitUntil(() => existsSync(timeoutGrandchildPidFile)), true);
    const timeoutGrandchildPid = Number(readFileSync(timeoutGrandchildPidFile, "utf8"));
    trackedPids.push(timeoutGrandchildPid);
    assert.equal(await waitUntil(() => !processAlive(workerByTimeout.pid) && !processAlive(timeoutGrandchildPid)), true);
  } finally {
    for (const pid of trackedPids) killProcessTree(pid);
    rmSync(dir, { recursive: true, force: true });
  }
});

test("startPrefetch clears inherited parent pid and passes custom timeout to the detached background process", async () => {
  const dir = mkdtempSync(join(tmpdir(), "fuyu-prefetch-detached-"));
  const root = join(dir, "prebuilt");
  const prevParent = process.env.FUYU_PREFETCH_PARENT_PID;
  try {
    const gonePid = spawnSync(process.execPath, ["-e", "0"]).pid;
    process.env.FUYU_PREFETCH_PARENT_PID = String(gonePid);
    const script = join(dir, "capture-env.mjs");
    writeFileSync(script, `
import { writeFileSync } from "node:fs";
import { join } from "node:path";
const rec = JSON.parse(process.argv[3]);
const outDir = join(process.argv[4], String(rec.windows));
writeFileSync(join(outDir, "env.json"), JSON.stringify({
  parentPid: process.env.FUYU_PREFETCH_PARENT_PID ?? null,
  timeoutMs: process.env.FUYU_PREFETCH_TIMEOUT_MS ?? null,
}));
`);
    startPrefetch(record, { root, script, timeout: 12345 });
    const envFile = join(prefetchDir(record, root), "env.json");
    assert.equal(await waitUntil(() => existsSync(envFile)), true);
    assert.deepEqual(JSON.parse(readFileSync(envFile, "utf8")), { parentPid: null, timeoutMs: "12345" });
  } finally {
    if (prevParent === undefined) delete process.env.FUYU_PREFETCH_PARENT_PID;
    else process.env.FUYU_PREFETCH_PARENT_PID = prevParent;
    rmSync(dir, { recursive: true, force: true });
  }
});
