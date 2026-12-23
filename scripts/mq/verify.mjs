import { spawn, spawnSync } from "node:child_process";
import { createWriteStream, existsSync, mkdirSync, readFileSync, writeFileSync } from "node:fs";
import os from "node:os";
import path from "node:path";
import { CHANGE_BASE_ENV, changesSince, ownBase } from "../heavy/changeBase.mjs";
import { PREPUSHED_SHA_ENV, prepushCommit, remoteConfig } from "../heavy/remote.mjs";
import { formatPostmergeReport, runPostmergeCheck } from "./postmergeCheck.mjs";
import { INTEGRATION_BRANCH, git, mainCheckoutOf, tryGit } from "./settings.mjs";
import { runCi } from "./verifyCi.mjs";
import { VERIFY_SUPERSEDED_EXIT, releaseOnExit, verifyLockFile, waitForVerifyLock } from "./verifyLock.mjs";
import { planIncrementalSteps, suggestBisect } from "./verifyScope.mjs";

export const STEPS = ["verify", "regression", "exe", "ci"];
const REGRESSION_JOBS_LOCAL = Math.min(6, Math.max(3, Math.floor(os.availableParallelism() / 3)));
const REGRESSION_JOBS_REMOTE = 6;
export const commandsFor = (regressionJobs) => ({
  verify: ["pnpm", "verify"],
  regression: ["pnpm", "test:regression", "--jobs", String(regressionJobs), "--fresh-deps"],
  exe: ["pnpm", "build:exe"],
});
const DOCS_ONLY = /(^docs\/|\.md$)/;
const WINDOWS = process.platform === "win32";
const VERIFIED_HISTORY_LIMIT = 20;

export function verifyDirOf(main) {
  return path.join(path.dirname(main), `${path.basename(main)}-verify`);
}

function commonDir(cwd = process.cwd()) {
  return path.resolve(cwd, git(["rev-parse", "--git-common-dir"], cwd));
}

export function recordFile(cwd = process.cwd()) {
  return path.join(commonDir(cwd), "fuyu-verify.json");
}

export function readRecord(cwd = process.cwd()) {
  try {
    return JSON.parse(readFileSync(recordFile(cwd), "utf8"));
  } catch {
    return null;
  }
}

export function verifyRequest(args) {
  const steps = [];
  const pages = [];
  let commit = null;
  let force = false;
  let noCi = false;
  let full = false;
  for (let i = 0; i < args.length; i++) {
    const arg = args[i];
    if (arg === "--only") {
      const parts = (arg) => (arg ?? "").split(",").filter(Boolean);
      const named = parts(args[++i]);
      while (parts(args[i + 1]).length && parts(args[i + 1]).every((step) => STEPS.includes(step))) named.push(...parts(args[++i]));
      const unknown = named.find((step) => !STEPS.includes(step));
      if (!named.length || unknown) return { error: `--only 后面写 ${STEPS.join("、")} 里的几项，用逗号或空格隔开，例如 --only verify,ci 或 --only verify ci。` };
      steps.push(...named);
    } else if (arg === "--pages") {
      while (args[i + 1] && !args[i + 1].startsWith("--")) pages.push(args[++i]);
      if (!pages.length) return { error: "--pages 后面写页面名中的词。" };
    } else if (arg === "--force") {
      force = true;
    } else if (arg === "--no-ci") {
      noCi = true;
    } else if (arg === "--full") {
      full = true;
    } else if (arg.startsWith("-")) {
      return { error: `verify 不认识参数 ${arg}。` };
    } else if (commit) {
      return { error: "只能写一个提交号。" };
    } else {
      commit = arg;
    }
  }
  if (noCi && steps.includes("ci")) return { error: "--no-ci 和 --only ci 不能一起写。" };
  const chosen = steps.length ? [...new Set(steps)] : pages.length ? ["regression"] : STEPS.filter((step) => !noCi || step !== "ci");
  if (pages.length && !chosen.includes("regression")) return { error: "--pages 只对 regression 有用。" };
  const result = { commit, steps: chosen, pages, force };
  if (full) result.full = true;
  return result;
}

export function failedPages(output) {
  return [...new Set(output.split("\n").map((line) => line.match(/^✗ (\S+)/)?.[1]).filter(Boolean))];
}

const coversAll = (failed, words) => failed.every((page) => words.some((word) => page.includes(word)));

export function nextRecord(previous, { sha, carry, results, pages, carriedSteps = null, now = Date.now() }) {
  const kept = previous && (previous.sha === sha || carry) ? previous : null;
  const passed = { ...(kept?.passed ?? {}) };
  let failed = kept?.failedPages ?? [];
  if (carriedSteps) {
    for (const [step, fromSha] of Object.entries(carriedSteps)) {
      passed[step] = { at: now, sha: fromSha };
      if (step === "regression") failed = [];
    }
  }
  for (const { step, ok, failedPages: pagesFailed = [] } of results) {
    if (step === "regression" && pages.length) {
      if (ok && coversAll(failed, pages)) {
        passed.regression = { at: now, sha };
        failed = [];
      } else if (!ok) {
        delete passed.regression;
        failed = [...new Set([...failed, ...pagesFailed])];
      }
      continue;
    }
    if (ok) passed[step] = { at: now, sha };
    else delete passed[step];
    if (step === "regression") failed = ok ? [] : pagesFailed;
  }
  const prior = Array.isArray(previous?.verifiedHistory) ? previous.verifiedHistory.filter((entry) => entry?.sha) : [];
  const baseHistory = previous && verifiedAt(previous, previous.sha) && !prior.some((entry) => entry.sha === previous.sha)
    ? [{ sha: previous.sha, at: now }, ...prior]
    : prior;
  const next = { sha, passed, failedPages: failed };
  const verifiedHistory = verifiedAt(next, sha)
    ? [{ sha, at: now }, ...baseHistory.filter((entry) => entry.sha !== sha)].slice(0, VERIFIED_HISTORY_LIMIT)
    : baseHistory;
  return verifiedHistory.length ? { ...next, verifiedHistory } : next;
}

export const verifiedAt = (record, sha) => record?.sha === sha && STEPS.every((step) => record.passed?.[step]);

export function verifiedCover(record, { sha, steps = STEPS, isAncestor = () => false }) {
  if (!record || !sha) return null;
  const covers = (candidate) => Boolean(candidate && (candidate === sha || isAncestor(sha, candidate)));
  if (record.sha && steps.every((step) => record.passed?.[step]) && covers(record.sha)) {
    return record.sha;
  }
  const history = Array.isArray(record.verifiedHistory) ? record.verifiedHistory : [];
  for (const entry of history) {
    if (covers(entry?.sha)) return entry.sha;
  }
  return null;
}

export function verificationRefusal({ record, target, files, unverified = false, only = false }) {
  if (only || unverified) return null;
  if (files.length && files.every((file) => DOCS_ONLY.test(file))) return null;
  if (verifiedAt(record, target)) return null;
  const done = record?.sha === target ? STEPS.filter((step) => record.passed?.[step]) : [];
  const short = target.slice(0, 9);
  return [
    `要合入的 ${short} 还没在固定提交上验证完（已过：${done.join("、") || "无"}）。`,
    `  先 pnpm mq:verify ${short}，全过了再 land；验的是别的提交就 --upto 到那个提交。`,
    "  只改了文档，或用户同意这批不验证时，加 --unverified。",
  ].join("\n");
}

function prepare(dir, sha, force) {
  const main = mainCheckoutOf();
  if (!existsSync(dir)) {
    console.log(`[verify] 第一次用，建验证目录 ${dir}（detached worktree）…`);
    git(["worktree", "add", "--detach", dir, sha], main);
  } else {
    const dirty = tryGit(["status", "--porcelain"], dir).out.split("\n").filter(Boolean);
    if (dirty.length && !force) {
      console.error(`[verify] 验证目录里有改动（多半是 --update-snapshots 写的快照），还没复制回主工作区：`);
      for (const line of dirty.slice(0, 20)) console.error(`  ${line}`);
      console.error(`  复制回去后加 --force 丢掉它们。`);
      return false;
    }
    git(["checkout", "--detach", "--force", sha], dir);
    if (force) tryGit(["clean", "-fdq"], dir);
  }
  console.log(`[verify] 验证目录停在 ${sha.slice(0, 9)}，安装依赖…`);
  const install = spawnSync("pnpm", ["install", "--frozen-lockfile"], { cwd: dir, shell: WINDOWS, stdio: ["ignore", "ignore", "inherit"] });
  return install.status === 0;
}

const HEARTBEAT_MS = 30_000;
const LAST_LINE_MAX = 90;

export function lastLineOf(text, previous = "") {
  const lines = text.replace(/\x1b\[[0-9;?]*[A-Za-z]/g, "").split(/[\r\n]+/).map((line) => line.trim()).filter(Boolean);
  const line = lines.at(-1);
  if (!line) return previous;
  return line.length > LAST_LINE_MAX ? `${line.slice(0, LAST_LINE_MAX - 1)}…` : line;
}

export function formatElapsed(ms) {
  const seconds = Math.max(0, Math.floor(ms / 1000));
  const minutes = Math.floor(seconds / 60);
  return minutes ? `${minutes}分${String(seconds % 60).padStart(2, "0")}秒` : `${seconds}秒`;
}

export function heartbeatLines(running, now = Date.now()) {
  return running.map(({ step, start, lastLine }) => `  … ${step} ${formatElapsed(now - start)}${lastLine ? ` · ${lastLine}` : ""}`);
}

function startHeartbeat(running) {
  const timer = setInterval(() => {
    const active = [...running.values()];
    if (active.length) console.log(heartbeatLines(active).join("\n"));
  }, HEARTBEAT_MS);
  timer.unref();
  return () => clearInterval(timer);
}

function runCiStep(sha, running) {
  const state = { step: "ci", start: Date.now(), lastLine: "" };
  running.set("ci", state);
  console.log("▶ ci 开始（推到 land 分支草稿 PR，在 GitHub Actions 上按改动范围跑唯一一次 CI）");
  return runCi({ sha, state }).then(({ ok, detail }) => {
    running.delete("ci");
    console.log(`${ok ? "✓" : "✗"} ci ${formatElapsed(Date.now() - state.start)}${detail ? ` ${detail}` : ""}`);
    return { step: "ci", ok };
  });
}

function runStep(step, dir, pages, logDir, running, { commands, extraEnv = {} }) {
  const [command, ...args] = commands[step];
  const file = path.join(logDir, `${step}.log`);
  const log = createWriteStream(file);
  const extra = step === "regression" ? pages : [];
  return new Promise((resolve) => {
    let output = "";
    const state = { step, start: Date.now(), lastLine: "" };
    running.set(step, state);
    console.log(`▶ ${step} 开始（日志 ${file}）`);
    const child = spawn(command, [...args, ...extra], {
      cwd: dir,
      env: { ...process.env, ...extraEnv },
      shell: WINDOWS,
      stdio: ["ignore", "pipe", "pipe"],
    });
    const take = (chunk) => {
      output += chunk;
      log.write(chunk);
      state.lastLine = lastLineOf(String(chunk), state.lastLine);
    };
    child.stdout.on("data", take);
    child.stderr.on("data", take);
    child.on("close", (code) => {
      log.end();
      running.delete(step);
      const ok = code === 0;
      console.log(`${ok ? "✓" : "✗"} ${step} ${formatElapsed(Date.now() - state.start)}（日志 ${file}）`);
      if (!ok) for (const line of output.trimEnd().split("\n").slice(-12)) console.log(`    ${line}`);
      resolve({ step, ok, failedPages: step === "regression" ? failedPages(output) : [] });
    });
  });
}

export async function verifyCommand(args, { postmergeCheck = runPostmergeCheck } = {}) {
  const request = verifyRequest(args);
  if (request.error) {
    console.error(`[verify] ${request.error}`);
    return 1;
  }
  const main = mainCheckoutOf();
  const found = tryGit(["rev-parse", "--verify", "--quiet", `${request.commit ?? INTEGRATION_BRANCH}^{commit}`], main);
  if (!found.ok || !found.out) {
    console.error(`[verify] 找不到提交 ${request.commit}。`);
    return 1;
  }
  const sha = found.out;
  const checkCovered = () => {
    const cover = verifiedCover(readRecord(main), {
      sha,
      steps: request.steps,
      isAncestor: (ancestor, descendant) => tryGit(["merge-base", "--is-ancestor", ancestor, descendant], main).ok,
    });
    if (!cover) return null;
    const shortSha = sha.slice(0, 9);
    const shortCover = cover.slice(0, 9);
    return cover === sha
      ? `[verify] ${shortSha} 已经验证通过（${request.steps.join("、")}），跳过重复验证。`
      : `[verify] ${shortSha} 已被已验证通过的更新提交 ${shortCover} 覆盖（包含 ${request.steps.join("、")}），跳过重复验证；可直接 pnpm mq:land --yes --upto ${shortCover} --body <文件>。`;
  };
  if (!args.includes("--only") && !request.pages.length) {
    const checked = postmergeCheck({ cwd: main, base: `origin/${INTEGRATION_BRANCH}`, head: sha });
    if (!checked.ok && checked.problems.every(({ check }) => check === "git")) {
      console.log(`[verify] 没法先做机械检查（${checked.problems[0].message}），接着排队；mq:land 推之前还会查。`);
    } else if (!checked.ok) {
      console.error(formatPostmergeReport(checked));
      console.error(`[verify] ${sha.slice(0, 9)} 还差：机械检查`);
      console.error("  没排队、没占用测试机器。修好再提交，验新的提交；确认是误报就加 --only <项> 跳过这一步。");
      return 1;
    }
  }
  const release = await waitForVerifyLock({
    file: verifyLockFile(commonDir(main)),
    sha,
    steps: request.steps,
    elapsed: formatElapsed,
    shouldSkip: checkCovered,
    isDescendant: (holderSha) => Boolean(holderSha && holderSha !== sha && tryGit(["merge-base", "--is-ancestor", sha, holderSha], main).ok),
  });
  if (release?.supersededBy) return VERIFY_SUPERSEDED_EXIT;
  if (!release) return 0;
  const unlock = releaseOnExit(release);
  try {
    return await runVerify(request, main, sha, { explicitOnly: args.includes("--only") });
  } finally {
    unlock();
  }
}

async function runVerify(request, main, sha, { explicitOnly = false } = {}) {
  const previous = readRecord(main);
  const isAncestor = (ancestor, descendant) => tryGit(["merge-base", "--is-ancestor", ancestor, descendant], main).ok;
  const diffFiles = (base, head) => {
    const out = tryGit(["diff", "--name-only", `${base}..${head}`], main);
    return out.ok ? out.out.split(/\r?\n/).filter(Boolean) : [];
  };
  const { runSteps, carried } = planIncrementalSteps({
    previous,
    sha,
    requestedSteps: request.steps,
    explicitOnly,
    pages: request.pages,
    full: Boolean(request.full),
    isAncestor,
    diffFiles,
    root: main,
  });
  const carriedNames = Object.keys(carried);
  if (carriedNames.length) {
    const bases = [...new Set(Object.values(carried).map((s) => s.slice(0, 9)))].join("、");
    console.log(`[verify] 对比上次已过提交 ${bases}：未改对应范围，自动沿用 ${carriedNames.join("、")}；本次只跑 ${runSteps.join("、") || "无"}（加 --full 可强制全跑）。`);
  }
  const base = ownBase(main);
  const { problem } = runSteps.includes("verify") ? changesSince(base, { cwd: main, head: sha }) : {};
  if (problem) {
    console.error(`[verify] ${sha.slice(0, 9)} ${problem}，没有可以验的改动。已经合入的不用再验；没合入就先 git fetch origin，看 origin/main 对不对。`);
    return 1;
  }
  const dir = verifyDirOf(main);
  const local = runSteps.filter((step) => step !== "ci");
  const remoteHost = remoteConfig();
  const usePrepushed = Boolean(remoteHost && local.length > 0 && !request.pages.length && prepushCommit(sha, remoteHost, { cwd: main, env: { ...process.env, [CHANGE_BASE_ENV]: base } }));
  let stepCwd = dir;
  const extraEnv = { [CHANGE_BASE_ENV]: base };
  if (usePrepushed) {
    console.log(`[verify] 已将 ${sha.slice(0, 9)} 一次性推到 ${remoteHost.host}，跳过本地验证目录安装，直接并行派发远程。`);
    stepCwd = main;
    extraEnv[PREPUSHED_SHA_ENV] = sha;
  } else if (local.length && !prepare(dir, sha, request.force)) {
    return 1;
  }
  const commands = commandsFor(remoteHost ? REGRESSION_JOBS_REMOTE : REGRESSION_JOBS_LOCAL);
  const logDir = path.join(commonDir(main), "fuyu-verify-logs");
  mkdirSync(logDir, { recursive: true });
  console.log(`[verify] 在 ${sha.slice(0, 9)} 上跑 ${runSteps.join("、")}${request.pages.length ? `（页面：${request.pages.join(" ")}）` : ""}，并行，各自排队…`);
  const running = new Map();
  const stopHeartbeat = startHeartbeat(running);
  const results = await Promise.all(
    runSteps.map((step) => (step === "ci" ? runCiStep(sha, running) : runStep(step, stepCwd, request.pages, logDir, running, { commands, extraEnv }))),
  );
  stopHeartbeat();
  const latestPrevious = readRecord(main);
  const carry = Boolean(latestPrevious && latestPrevious.sha !== sha && isAncestor(latestPrevious.sha, sha));
  const record = nextRecord(latestPrevious, { sha, carry, results, pages: request.pages, carriedSteps: carried });
  writeFileSync(recordFile(main), JSON.stringify(record, null, 2));
  if (carry) {
    const carriedAll = STEPS.filter((step) => record.passed[step] && record.passed[step].sha !== sha);
    if (carriedAll.length) console.log(`[verify] 沿用先前已过的：${carriedAll.join("、")}（之后的提交只改了这次重跑的部分时才算数，拿不准就加 --full 全跑）`);
  }
  if (verifiedAt(record, sha)) {
    console.log(`\n✓ ${sha.slice(0, 9)} 验证完了：pnpm mq:land --yes --upto ${sha.slice(0, 9)} --body <文件>`);
    return 0;
  }
  const missing = STEPS.filter((step) => !record.passed[step]);
  console.log(`\n[verify] ${sha.slice(0, 9)} 还差：${missing.join("、")}${record.failedPages.length ? `；挂的页：${record.failedPages.join(" ")}` : ""}`);
  const rangeBase = latestPrevious?.sha && latestPrevious.sha !== sha && isAncestor(latestPrevious.sha, sha) ? latestPrevious.sha : `origin/${INTEGRATION_BRANCH}`;
  const batchCommits = tryGit(["rev-list", "--reverse", "--no-merges", `${rangeBase}..${sha}`], main).out.split("\n").filter(Boolean);
  const bisect = suggestBisect(batchCommits);
  if (bisect) {
    console.log(`  本批包含 ${bisect.count} 个提交（${bisect.first.slice(0, 9)}..${bisect.last.slice(0, 9)}），可先二分定位坏提交：pnpm mq:verify ${bisect.midpoint.slice(0, 9)}`);
  }
  console.log("  在主工作区修好、提交，再 pnpm mq:verify 验新的提交；只重跑挂的：--only <项> 或 --pages <词…>");
  if (missing.includes("ci")) console.log("  ci 没跑或没过：有网后 pnpm mq:verify --only ci；用户同意不等 CI 时 land 加 --unverified");
  return 1;
}
