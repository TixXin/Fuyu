#!/usr/bin/env node
import { spawnSync } from "node:child_process";
import path from "node:path";
import { fileURLToPath } from "node:url";
import { targetDir, TARGET_ROOT_ENV } from "../build-dirs.mjs";
import { backgroundBuildEnv } from "../build-load.mjs";
import { pruneMainTarget } from "../prune-build-cache.mjs";
import { acquireBrowsers, browserCap, isRegression, wantedBrowsers, withBrowsers } from "./browsers.mjs";
import { acquire, DEFAULT_CARGO_TARGET_DIR, explicitCargoTargetDir, HEAVY_ENV, isCargoBuild, laneOf, queueDir, slotCount } from "./queue.mjs";
import { configFile, isTestCommand, LOCAL_TESTS_ENV, remoteConfig, runRemote } from "./remote.mjs";

export function parseArgs(argv) {
  const split = argv.indexOf("--");
  const own = split === -1 ? [] : argv.slice(0, split);
  const command = split === -1 ? argv : argv.slice(split + 1);
  const at = own.indexOf("--label");
  const label = at === -1 ? null : own[at + 1] ?? null;
  const laneAt = own.indexOf("--lane");
  const lane = laneAt === -1 ? null : own[laneAt + 1] ?? null;
  return { label: label ?? command.join(" ").slice(0, 60), lane, command };
}

export function run(argv, env = process.env, { afterJob = () => pruneMainTarget({ quiet: true }), spawn = spawnSync, log = console.log, remote = runRemote } = {}) {
  const { label, lane, command } = parseArgs(argv);
  if (!command.length) {
    console.error("用法：pnpm heavy [--label <名字>] [--lane <构建目录>] -- <命令…>");
    return 2;
  }
  const tests = isTestCommand(command.join(" "));
  const remoteHost = env[HEAVY_ENV] === "1" ? null : remoteConfig(env, undefined, { tests });
  if (remoteHost) {
    const code = remote(argv, remoteHost, { env, log });
    if (code !== null) return code;
    if (remoteHost.fallback !== "local") {
      const local = tests
        ? `测试不自己改到本机跑（会把 CPU 占满）：把这件事告诉用户，用户同意了才加 ${LOCAL_TESTS_ENV}=1`
        : "用户要求在本机出包（例如 Mac 上的 Fuyu.app）才加 FUYU_HEAVY_REMOTE=off";
      log(`[heavy:remote] 按 ${configFile(env)} 的设置不退回本机跑，这次没跑。等远程恢复后重试；${local}。`);
      return 75;
    }
    log("[heavy:remote] 改在本机跑。");
  }
  const defaultTarget = isCargoBuild(command) && !explicitCargoTargetDir(command, env);
  const cargoTargetDir = env[TARGET_ROOT_ENV]?.trim() ? targetDir("", "agents", env) : DEFAULT_CARGO_TARGET_DIR;
  if (defaultTarget) {
    log(`[heavy] 未指定构建目录，默认设 CARGO_TARGET_DIR=${cargoTargetDir}`);
  }
  const jobEnv = {
    ...env,
    [HEAVY_ENV]: "1",
    ...backgroundBuildEnv(env),
    ...(defaultTarget ? { CARGO_TARGET_DIR: cargoTargetDir } : {}),
  };
  const options = { stdio: "inherit", shell: process.platform === "win32", env: jobEnv };
  if (env[HEAVY_ENV] === "1") return spawn(command[0], command.slice(1), options).status ?? 1;
  let job = command;
  let release;
  if (isRegression(command)) {
    const want = wantedBrowsers(command, jobEnv);
    const cap = browserCap(jobEnv);
    const held = acquireBrowsers({ label, want, dir: queueDir(jobEnv), cap, log });
    release = held.release;
    job = withBrowsers(command, held.granted);
    log(`[heavy] 回归页开 ${held.granted} 个浏览器（要 ${want} 个，全机器最多 ${cap} 个，和 Rust 构建的名额分开）`);
  } else {
    release = acquire({ label, lane: lane ?? laneOf(command, jobEnv), dir: queueDir(jobEnv), slots: slotCount(jobEnv), log });
  }
  try {
    const result = spawn(job[0], job.slice(1), options);
    if (result.error) console.error(`[heavy] 启动失败：${result.error.message}`);
    return result.status ?? 1;
  } finally {
    release();
    afterJob();
  }
}

if (process.argv[1] && path.resolve(process.argv[1]) === fileURLToPath(import.meta.url)) {
  process.exit(run(process.argv.slice(2)));
}
