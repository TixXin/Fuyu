import { execFileSync } from "node:child_process";
import { existsSync, mkdirSync, rmSync, writeFileSync } from "node:fs";
import os from "node:os";
import path from "node:path";
import { inflateRawSync } from "node:zlib";
import { browserCost, changedPagesJobs, isRegression, wantedBrowsers } from "./browsers.mjs";
import { alive, isCargoBuild, isPluginBuild, readSlots } from "./queue.mjs";

export const DEFAULT_LIGHT_WORKTREES = 4;
export const DEFAULT_MAX_LOCAL_LOAD = 5;
export const DEFAULT_MAX_LOCAL_JOBS = 2;
const TASKPOLICY = "/usr/sbin/taskpolicy";

export function decodeTestChangedPlan(command) {
  const words = command.map(String);
  const runnerAt = words.findIndex((word) => /(^|[\\/])test-changed\.mjs$/.test(word));
  if (runnerAt === -1) return null;
  const planAt = words.indexOf("--plan", runnerAt);
  if (planAt === -1 || !words[planAt + 1]) return null;
  try {
    return JSON.parse(inflateRawSync(Buffer.from(words[planAt + 1], "base64url")).toString("utf8"));
  } catch {
    return null;
  }
}

function countTestFiles(words) {
  return words.filter((word) => /\.test\.[cm]?[jt]sx?$/.test(word)).length;
}

function isSmallCargoJob(words) {
  if (isPluginBuild(words)) return true;
  const at = words.findIndex((word) => /(^|[\\/])cargo(\.exe)?$/i.test(word));
  const own = words.slice(at + 1, words.includes("--") ? words.indexOf("--", at) : undefined);
  if (own.includes("--workspace") || own.includes("--all")) return false;
  if (own.find((word) => !word.startsWith("+") && !word.startsWith("-")) === "check") return true;
  return own.some((word) => word === "-p" || word === "--package" || /^(-p|--package=)./.test(word));
}

export function classifyJob(command) {
  const words = command.map(String);
  const joined = words.join(" ");
  if (words.some((word) => /(^|[\\/])(build-exe|windows-build)\.mjs$/.test(word)) || /\bbuild:exe\b|\btauri\s+build\b/.test(joined)) {
    return { tier: "rust-release", pool: "rust", cpu: 8, ramGB: 6, localEligible: false };
  }
  if (isCargoBuild(words)) {
    const release = words.includes("--release") || words.includes("-r");
    return release
      ? { tier: "rust-release", pool: "rust", cpu: 8, ramGB: 6, localEligible: false }
      : isSmallCargoJob(words)
        ? { tier: "rust-check", pool: "rust", cpu: 3, ramGB: 3, localEligible: false }
        : { tier: "rust-dev", pool: "rust", cpu: 6, ramGB: 4, localEligible: false };
  }
  if (words.some((word) => /(^|[\\/])land-check\.mjs$/.test(word)) || /(^|\s)pnpm(\s+run)?\s+verify(?=$|\s)/.test(joined)) {
    return { tier: "rust-dev", pool: "rust", cpu: 6, ramGB: 4, localEligible: false };
  }
  if (isRegression(words)) {
    return { tier: "regression", pool: "light", ...browserCost(wantedBrowsers(words)), localEligible: false };
  }
  const plan = decodeTestChangedPlan(words);
  if (plan) {
    const pages = Array.isArray(plan.pages) ? plan.pages.length : 0;
    const browsers = pages > 0 ? browserCost(changedPagesJobs(pages)) : { cpu: 0, ramGB: 0 };
    if ((plan.rust !== null && plan.rust !== undefined) || plan.next?.length) {
      return { tier: "rust-dev", pool: "rust", cpu: Math.max(6, browsers.cpu), ramGB: Math.max(4, browsers.ramGB), localEligible: false };
    }
    if (pages > 0) {
      return { tier: "regression", pool: "light", ...browsers, localEligible: false };
    }
    const testCount = Array.isArray(plan.tests) ? plan.tests.length : 0;
    if (testCount <= 20) {
      return { tier: "js-light", pool: "light", cpu: 2, ramGB: 1.5, localEligible: true };
    }
    return { tier: "js-medium", pool: "light", cpu: 3, ramGB: 2, localEligible: false };
  }
  if (/\beslint\b/.test(joined)) {
    return { tier: "js-light", pool: "light", cpu: 2, ramGB: 1.5, localEligible: true };
  }
  if (/\bnode(\.exe)?\b/.test(words[0] ?? "") && words.includes("--test")) {
    const count = countTestFiles(words);
    const small = count > 0 && count <= 20 && !words.some((word) => word.includes("*"));
    return small
      ? { tier: "js-light", pool: "light", cpu: 2, ramGB: 1.5, localEligible: true }
      : { tier: "js-medium", pool: "light", cpu: 3, ramGB: 2, localEligible: false };
  }
  if (/\btsc\b/.test(joined) && words.some((word) => /tsconfig\.json$/.test(word))) {
    return { tier: "js-light", pool: "light", cpu: 2, ramGB: 1.5, localEligible: true };
  }
  if (/(^|\s)pnpm(\s+run)?\s+(check|test|build)(?=$|\s)/.test(joined) || /\btsc\b/.test(joined)) {
    return { tier: "js-medium", pool: "light", cpu: 3, ramGB: 2, localEligible: false };
  }
  return { tier: "js-light", pool: "light", cpu: 2, ramGB: 1.5, localEligible: false };
}

function positiveNumber(value) {
  const parsed = Number(value);
  return Number.isFinite(parsed) && parsed > 0 ? parsed : null;
}

export function hostBudget({
  cpus = os.availableParallelism(),
  totalRamGB = os.totalmem() / (1024 ** 3),
  env = process.env,
} = {}) {
  const cpuReserve = Math.max(2, Math.floor(cpus * 0.1));
  const ramReserve = Math.min(16, Math.max(4, Math.floor(totalRamGB * 0.25)));
  const cpuBudget = positiveNumber(env.FUYU_HEAVY_CPU_BUDGET) ?? Math.max(2, cpus - cpuReserve);
  const ramBudgetGB = positiveNumber(env.FUYU_HEAVY_RAM_BUDGET_GB) ?? Math.max(4, Math.floor(totalRamGB - ramReserve));
  const defaultMinFree = totalRamGB >= 48 ? 8 : totalRamGB >= 20 ? 4 : 2;
  const minFreeRamGB = positiveNumber(env.FUYU_HEAVY_MIN_FREE_RAM_GB) ?? defaultMinFree;
  return { cpuBudget, ramBudgetGB, minFreeRamGB };
}

export function readMacHealth({
  platform = process.platform,
  readPressure = () => {
    const out = execFileSync("sysctl", ["-n", "kern.memorystatus_vm_pressure_level"], { encoding: "utf8", stdio: ["ignore", "pipe", "ignore"] }).trim();
    const parsed = Number(out);
    return Number.isInteger(parsed) ? parsed : null;
  },
  readLoad = () => os.loadavg()[0],
} = {}) {
  if (platform !== "darwin") return { pressure: null, load1m: readLoad() };
  let pressure = null;
  try {
    pressure = readPressure();
  } catch {
    pressure = null;
  }
  return { pressure, load1m: readLoad() };
}

export function evaluateHybridRoute({
  command,
  config,
  platform = process.platform,
  health = null,
  localLightHeld = 0,
}) {
  const job = classifyJob(command);
  if (platform !== "darwin" || config?.mode !== "hybrid") {
    return { target: "remote", job, reason: "remote-only" };
  }
  if (!job.localEligible) {
    return { target: "remote", job, reason: `任务级别 ${job.tier} 固定走远程 ${job.pool} 池` };
  }
  const maxLoad = config.maxLocalLoad ?? DEFAULT_MAX_LOCAL_LOAD;
  const maxJobs = config.maxLocalJobs ?? DEFAULT_MAX_LOCAL_JOBS;
  const current = health ?? readMacHealth({ platform });
  if (current.pressure !== 1) {
    return { target: "remote", job, reason: `Mac 内存压力 ${current.pressure ?? "未知"}（非正常 1），转远程轻池` };
  }
  if (!Number.isFinite(current.load1m) || current.load1m >= maxLoad) {
    return { target: "remote", job, reason: `Mac 负载 ${current.load1m.toFixed(2)} ≥ ${maxLoad}，转远程轻池` };
  }
  if (localLightHeld >= maxJobs) {
    return { target: "remote", job, reason: `Mac 能效核轻槽已满（${localLightHeld}/${maxJobs}），转远程轻池` };
  }
  return { target: "mac-local", job, reason: `Mac 健康（压力 1，负载 ${current.load1m.toFixed(2)}），走本地能效核（taskpolicy -b）` };
}

export function tryClaimMacLightSlot({
  dir,
  maxJobs = DEFAULT_MAX_LOCAL_JOBS,
  label = "js-light",
  isAlive = alive,
  now = Date.now,
  pid = process.pid,
} = {}) {
  const slotDir = path.join(dir, "mac-light");
  mkdirSync(slotDir, { recursive: true });
  const held = readSlots(slotDir, { isAlive, now });
  if (held.length >= maxJobs) return null;
  for (let index = 0; index < maxJobs; index += 1) {
    const slot = path.join(slotDir, `light-${index}`);
    try {
      mkdirSync(slot);
    } catch {
      continue;
    }
    writeFileSync(path.join(slot, "owner.json"), JSON.stringify({ pid, label, since: now() }));
    return () => rmSync(slot, { recursive: true, force: true });
  }
  return null;
}

export function wrapWithTaskpolicy(command, platform = process.platform, exists = existsSync) {
  if (platform === "darwin" && exists(TASKPOLICY)) {
    return [TASKPOLICY, "-b", ...command];
  }
  return command;
}
