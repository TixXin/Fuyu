import { spawnSync } from "node:child_process";
import { cpSync, existsSync, mkdtempSync, rmSync } from "node:fs";
import os from "node:os";
import { join } from "node:path";
import { configFile, remoteConfig, runRemote, SSH } from "../heavy/remote.mjs";
import { RELEASE_ENV } from "../heavy/releasePass.mjs";
import { releaseClock } from "./timing.mjs";
import { checkWindowsBuild, clearWindowsBuild } from "./windows-build.mjs";

export function windowsRemoteProblem({ config = remoteConfig(), platform = process.platform } = {}) {
  if (platform !== "darwin") return null;
  if (!config) return `this Mac has no Windows machine for pnpm heavy in ${configFile()}, so Windows cannot be built off GitHub`;
  return null;
}

export function remoteDest(config, version) {
  return `${config.root}/out/release-windows-${version}`;
}

export function remoteArgs(config, version) {
  return ["--label", `release-windows ${version}`, "--", "node", "scripts/release/windows-build.mjs", "remote", version, remoteDest(config, version)];
}

export function copyBack(config, dest, releaseDir, { spawn = spawnSync } = {}) {
  const tmp = mkdtempSync(join(os.tmpdir(), "fuyu-windows-"));
  try {
    const copied = spawn("scp", ["-q", "-r", ...SSH, `${config.host}:${dest}`, tmp], { stdio: ["ignore", "ignore", "pipe"], encoding: "utf8" });
    if (copied.status !== 0) return `could not copy the Windows build back from ${config.host}: ${(copied.stderr || "").trim() || `scp exit ${copied.status}`}`;
    const got = join(tmp, dest.split("/").pop());
    if (!existsSync(got)) return `${config.host} sent nothing back from ${dest}`;
    cpSync(got, releaseDir, { recursive: true });
    return null;
  } finally {
    rmSync(tmp, { recursive: true, force: true });
  }
}

export function buildWindowsRemote({ version, releaseDir, config = remoteConfig(), remote = runRemote, copy = copyBack, check = checkWindowsBuild, clock = releaseClock, log = console.log, cwd = process.cwd() }) {
  if (!config) return windowsRemoteProblem({ config, platform: "darwin" });
  log(`Building Windows on ${config.host} instead of GitHub Actions.`);
  const code = remote(remoteArgs(config, version), config, { cwd, env: { ...process.env, [RELEASE_ENV]: "1" }, log });
  if (code === null) return `could not reach ${config.host} to build Windows`;
  if (code !== 0) return `the Windows build on ${config.host} failed (exit ${code})`;
  clearWindowsBuild(releaseDir);
  const problem = copy(config, remoteDest(config, version), releaseDir);
  if (problem) return problem;
  clock.done(`Windows build on ${config.host}`, `Built Windows on ${config.host} and copied it here.`);
  return check(releaseDir, version, { clock });
}
