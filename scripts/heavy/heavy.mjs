#!/usr/bin/env node
import { spawnSync } from "node:child_process";
import { existsSync, statSync } from "node:fs";
import path from "node:path";
import { fileURLToPath } from "node:url";
import { targetDir, TARGET_ROOT_ENV } from "../build/build-dirs.mjs";
import { backgroundBuildEnv } from "../build/build-load.mjs";
import { pruneMainTarget } from "../build/prune-build-cache.mjs";
import { acquireBrowsers, browserCap, browserRuns, isRegression, wantedBrowsers, withBrowsers } from "./browsers.mjs";
import { compilesHere, makeRoom } from "./disk.mjs";
import { commitReader } from "./memory.mjs";
import { acquire, DEFAULT_CARGO_TARGET_DIR, explicitCargoTargetDir, HEAVY_ENV, isCargoBuild, laneOf, loadLimit, otherTargetDir, queueDir, slotCount, targetRootOf } from "./queue.mjs";
import { claimRelease, RELEASE_ENV, releaseJob } from "./releasePass.mjs";
import { configFile, isTestCommand, LOCAL_TESTS_ENV, remoteConfig, runRemote } from "./remote.mjs";
import { classifyJob, evaluateHybridRoute, hostBudget, tryClaimMacLightSlot, wrapWithTaskpolicy } from "./resources.mjs";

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

export function quoteWindowsCmdArg(arg) {
  const value = String(arg);
  if (value.length > 0 && !/[\s"&|<>^()%]/.test(value)) return value;
  return `"${value.replace(/(\\*)"/g, '$1$1\\"').replace(/(\\+)$/, "$1$1")}"`;
}

function isFile(filePath) {
  try {
    return existsSync(filePath) && statSync(filePath).isFile();
  } catch {
    return false;
  }
}

export function resolveWindowsExecutable(command, env = process.env) {
  const raw = String(command ?? "").trim();
  if (!raw) return null;
  const pathExtRaw = env.PATHEXT ?? env.Pathext ?? ".COM;.EXE;.BAT;.CMD";
  const exts = pathExtRaw.split(";").map((ext) => ext.trim()).filter(Boolean);
  const hasExt = /\.[A-Za-z0-9]+$/.test(raw);
  const tryAt = (base) => {
    if (hasExt && isFile(base)) return base;
    for (const ext of exts) {
      const candidate = `${base}${ext}`;
      if (isFile(candidate)) return candidate;
    }
    return hasExt ? null : (isFile(base) ? base : null);
  };
  if (raw.includes("/") || raw.includes("\\") || /^[A-Za-z]:/.test(raw)) {
    return tryAt(raw);
  }
  const pathValue = env.PATH ?? env.Path ?? "";
  for (const dir of pathValue.split(";")) {
    const trimmed = dir.trim().replace(/^"(.*)"$/, "$1");
    if (!trimmed) continue;
    const found = tryAt(path.win32.join(trimmed, raw));
    if (found) return found;
  }
  return null;
}

export function resolveSpawnSpec(command, env = process.env, platform = process.platform, resolver = resolveWindowsExecutable) {
  const [rawCmd, ...args] = command;
  if (platform !== "win32") {
    return { file: rawCmd, args, options: { shell: false } };
  }
  const resolved = resolver(rawCmd, env);
  const target = resolved ?? rawCmd;
  if (/\.(?:cmd|bat)$/i.test(target)) {
    const comspec = env.ComSpec || env.COMSPEC || "cmd.exe";
    const line = [quoteWindowsCmdArg(target), ...args.map(quoteWindowsCmdArg)].join(" ");
    return {
      file: comspec,
      args: ["/d", "/s", "/c", `"${line}"`],
      options: { shell: false, windowsVerbatimArguments: true },
    };
  }
  return { file: target, args, options: { shell: false } };
}

const USAGE = "用法：pnpm heavy [--label <名字>] [--lane <构建目录>] -- <命令…>";
const HELP = new Set(["--help", "-h"]);
const IDLE_ABORT_EXIT = 124;
const RETRY_ON_IDLE = new Set(["verify", "build:exe", "test:regression"]);

export function run(argv, env = process.env, { afterJob = () => pruneMainTarget({ quiet: true, onlyWhenDue: true }), spawn = spawnSync, log = console.log, remote = runRemote, macHealth = null, hostOf = remoteConfig, releaseOf = releaseJob, room = makeRoom } = {}) {
  const split = argv.indexOf("--");
  if (argv.slice(0, split === -1 ? 1 : split).some((arg) => HELP.has(arg))) {
    log(USAGE);
    return 0;
  }
  const { label, lane, command } = parseArgs(argv);
  if (!command.length) {
    console.error(USAGE);
    return 2;
  }
  const tests = isTestCommand(command.join(" "));
  const remoteHost = env[HEAVY_ENV] === "1" ? null : hostOf(env, undefined, { tests });
  if (remoteHost) {
    const decision = evaluateHybridRoute({ command, config: remoteHost, health: macHealth });
    if (decision.target === "mac-local") {
      const releaseLight = tryClaimMacLightSlot({ dir: queueDir(env), maxJobs: remoteHost.maxLocalJobs, label });
      if (releaseLight) {
        log(`[heavy:hybrid] ${decision.reason}`);
        const localEnv = { ...env, [HEAVY_ENV]: "1" };
        const wrapped = wrapWithTaskpolicy(command);
        try {
          const spec = resolveSpawnSpec(wrapped, localEnv);
          const result = spawn(spec.file, spec.args, { stdio: "inherit", env: localEnv, ...spec.options });
          if (result.error) console.error(`[heavy] 启动失败：${result.error.message}`);
          return result.status ?? 1;
        } finally {
          releaseLight();
        }
      }
      log("[heavy:hybrid] Mac 能效核轻槽已满，转远程轻池。");
    } else if (remoteHost.mode === "hybrid" && decision.job.localEligible) {
      log(`[heavy:hybrid] ${decision.reason}`);
    }
    let code = remote(argv, remoteHost, { env, log });
    if (code === IDLE_ABORT_EXIT && RETRY_ON_IDLE.has(label)) {
      log(`[heavy:remote] ${label} 可以重跑，无输出被中止后自动重试一次。`);
      code = remote(argv, remoteHost, { env, log });
    }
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
  const jobInfo = classifyJob(command);
  const other = otherTargetDir(command);
  const defaultTarget = isCargoBuild(command) && !explicitCargoTargetDir(command, env) && other?.set !== false;
  const cargoTargetDir = other?.dir ?? (env[TARGET_ROOT_ENV]?.trim() ? targetDir("", "agents", env) : DEFAULT_CARGO_TARGET_DIR);
  if (defaultTarget) {
    log(`[heavy] 未指定构建目录，默认设 CARGO_TARGET_DIR=${cargoTargetDir}`);
  }
  const jobEnv = {
    ...env,
    [HEAVY_ENV]: "1",
    ...backgroundBuildEnv(env),
    ...(defaultTarget ? { CARGO_TARGET_DIR: cargoTargetDir } : {}),
  };
  delete jobEnv[RELEASE_ENV];
  const baseOptions = { stdio: "inherit", env: jobEnv };
  const launch = (cmd) => {
    const spec = resolveSpawnSpec(cmd, jobEnv);
    return spawn(spec.file, spec.args, { ...baseOptions, ...spec.options });
  };
  const freeCommit = commitReader();
  const openBrowsers = (endPass = null) => {
    const want = wantedBrowsers(command, jobEnv);
    const cap = browserCap(jobEnv);
    const held = acquireBrowsers({ label, want, dir: queueDir(jobEnv), cap, release: Boolean(endPass), freeCommit, minFreeGB: hostBudget({ env: jobEnv }).minFreeRamGB, log });
    log(`[heavy] 回归页开 ${held.granted} 个浏览器（要 ${want} 个，全机器最多 ${cap} 个，和 Rust 构建的名额分开）`);
    return { job: withBrowsers(command, held.granted), release: held.release };
  };
  if (env[HEAVY_ENV] === "1") {
    if (!isRegression(command)) return launch(command).status ?? 1;
    const { job, release } = openBrowsers();
    try {
      return launch(job).status ?? 1;
    } finally {
      release();
    }
  }
  const kind = releaseOf(command, env, { log });
  const endPass = kind ? claimRelease({ dir: queueDir(jobEnv), kind, label }) : null;
  if (kind) log(endPass ? "[heavy] 发版任务，排在最前面；已经在跑的不停。" : `[heavy] 已经有一个发版的 ${kind} 任务，这个照常排队。`);
  let job = command;
  let release;
  if (isRegression(command)) {
    ({ job, release } = openBrowsers(endPass));
  } else {
    const explicitSlots = Number(jobEnv.FUYU_HEAVY_SLOTS);
    const useWeighted = !(Number.isInteger(explicitSlots) && explicitSlots > 0);
    release = acquire({
      label,
      lane: lane ?? laneOf(command, jobEnv),
      targetRoot: targetRootOf(command, jobEnv),
      release: Boolean(endPass),
      dir: queueDir(jobEnv),
      slots: slotCount(jobEnv),
      maxLoad: loadLimit(jobEnv),
      budget: useWeighted ? hostBudget({ env: jobEnv }) : null,
      cost: useWeighted ? { cpu: jobInfo.cpu, ramGB: jobInfo.ramGB } : null,
      freeCommit,
      browsers: (jobs) => browserRuns(queueDir(jobEnv), jobs),
      log,
    });
  }
  try {
    if (compilesHere(command, jobInfo, env) && !room(targetRootOf(command, jobEnv), { clean: afterJob, log })) return 75;
    const result = launch(job);
    if (result.error) console.error(`[heavy] 启动失败：${result.error.message}`);
    return result.status ?? 1;
  } finally {
    try {
      if (!isRegression(command)) afterJob();
    } finally {
      release();
      endPass?.();
    }
  }
}

if (process.argv[1] && path.resolve(process.argv[1]) === fileURLToPath(import.meta.url)) {
  process.exit(run(process.argv.slice(2)));
}
