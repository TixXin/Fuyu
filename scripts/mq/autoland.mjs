import { spawn as spawnAsync, spawnSync } from "node:child_process";
import { createWriteStream, existsSync, mkdirSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import path from "node:path";
import { fileURLToPath } from "node:url";
import { alive } from "../heavy/queue.mjs";
import { dispatchDir, notify, raiseAlert, readAlert, requestReview, retryAlerts, selfcheck } from "./autolandAlert.mjs";
import { holdCommand, openAlertRound } from "./autolandHold.mjs";
import { github as realGitHub } from "./github.mjs";
import { autolandRequest, batchDue, batchKind, openReleasePr, failedChecks, hasDoneReply, insertLandLogRow, landLogRow, mergedIssues, mergedPr, v3Hold } from "./autolandPlan.mjs";
import { INTERVAL_MINUTES, installSchedule, uninstallSchedule } from "./autolandSchedule.mjs";
import { takeLandLock } from "./landLock.mjs";
import { peerSync } from "./peer.mjs";
import { ONE_EXIT, configuredPeer, followsPeer } from "./peerLink.mjs";
import { INTEGRATION_BRANCH, tryGit } from "./settings.mjs";

const ROOT = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "..", "..");
const V3_PROGRESS = "docs/architecture/plugins/v3-progress.md";
const LAND_LOG = "docs/architecture/workflow/land-log.md";
const STEP_TIMEOUT_MS = { verify: 150 * 60_000, land: 30 * 60_000, wait: 120 * 60_000, peer: 20 * 60_000 };

function holderAlive(file, isAlive = alive) {
  try {
    const holder = JSON.parse(readFileSync(file, "utf8"));
    return Number.isInteger(holder?.pid) && isAlive(holder.pid) ? holder : null;
  } catch {
    return null;
  }
}

export function pendingBatch(root, tip = "HEAD") {
  const out = tryGit(["log", "--reverse", "--no-merges", "--format=%H%x1f%ct%x1f%s", `origin/${INTEGRATION_BRANCH}..${tip}`], root).out;
  return out.split("\n").filter(Boolean).map((line) => {
    const [sha, time, subject] = line.split("\x1f");
    const files = tryGit(["show", "--name-only", "--format=", sha], root).out.split("\n").filter(Boolean);
    return { sha, at: Number(time) * 1000, subject, logOnly: files.length === 1 && files[0] === LAND_LOG };
  });
}

export function batchTarget(root, commits, tip) {
  const last = commits.at(-1)?.sha;
  return last && pendingBatch(root, last).length < commits.length ? tip : last;
}

function commitLandLog(root) {
  const result = tryGit(["commit", "--quiet", "-m", "docs(workflow): log the autoland land", "--", LAND_LOG], root);
  return result.ok;
}

function changedFiles(root, sha) {
  return tryGit(["diff", "--name-only", `origin/${INTEGRATION_BRANCH}...${sha}`], root).out.split("\n").filter(Boolean);
}

function declaresHostService(root, sha, file) {
  return [sha, `origin/${INTEGRATION_BRANCH}`].some((ref) => tryGit(["show", `${ref}:${file}`], root).out.includes("#[host_service"));
}

function runMq(root, args, logFile, timeoutMs) {
  return new Promise((resolve) => {
    const log = createWriteStream(logFile, { flags: "a" });
    log.write(`\n$ pnpm mq:${args.join(" ")}\n`);
    let output = "";
    const child = spawnAsync(process.execPath, [path.join(root, "scripts", "mq", "mq.mjs"), ...args], { cwd: root, stdio: ["ignore", "pipe", "pipe"] });
    const take = (chunk) => {
      output += chunk;
      log.write(chunk);
    };
    child.stdout.on("data", take);
    child.stderr.on("data", take);
    const timer = setTimeout(() => {
      take(`\n[autoland] ${Math.round(timeoutMs / 60_000)} 分钟还没结束，判为卡住，已停止这一步。\n`);
      child.kill();
    }, timeoutMs);
    child.on("close", (code) => {
      clearTimeout(timer);
      log.end();
      resolve({ code: code ?? 1, output, stuck: output.includes("判为卡住") });
    });
  });
}

function gh(args, root) {
  const result = spawnSync("gh", args, { cwd: root, encoding: "utf8", stdio: ["ignore", "pipe", "pipe"], shell: process.platform === "win32" });
  return result.status === 0 ? result.stdout.trim() : null;
}

function closeDoneIssues(root, numbers, log) {
  const login = gh(["api", "user", "--jq", ".login"], root);
  const kept = [];
  for (const number of numbers) {
    const raw = gh(["issue", "view", String(number), "--json", "comments,state"], root);
    let issue = null;
    try {
      issue = raw ? JSON.parse(raw) : null;
    } catch {
      issue = null;
    }
    if (issue?.state === "OPEN" && login && hasDoneReply(issue.comments ?? [], login) && gh(["issue", "close", String(number)], root) !== null) {
      log(`[autoland] 关了 issue #${number}（作者写过完成回复）`);
    } else if (issue?.state !== "CLOSED") kept.push(number);
  }
  return kept;
}

function appendLandLog(root, row) {
  const file = path.join(root, LAND_LOG);
  if (!existsSync(file)) return false;
  const next = insertLandLogRow(readFileSync(file, "utf8"), row);
  if (next === null) return false;
  writeFileSync(file, next);
  return true;
}

function alertBatchLanded(batch, root) {
  tryGit(["fetch", "--quiet", "origin", "main"], root);
  return tryGit(["merge-base", "--is-ancestor", batch, "origin/main"], root).ok;
}

export async function autoland(options, deps = {}) {
  const { root = ROOT, env = process.env, now = Date.now, log = console.log, run = runMq, alert = raiseAlert, review = requestReview, platform = process.platform, isAlive = alive, closeIssues = closeDoneIssues, notifyUser = notify, openPrHeads = () => realGitHub.openPrHeads(), wake = null, syncPeer = peerSync } = deps;
  const dir = dispatchDir(env);
  const common = path.resolve(root, tryGit(["rev-parse", "--git-common-dir"], root).out.trim() || ".git");
  if (!options.dryRun) syncPeer({ cwd: root, env, log });
  let existing = readAlert(dir);
  if (existing?.batch && alertBatchLanded(existing.batch, root)) {
    log(`[autoland] 报警里那批（${existing.batch.slice(0, 9)}）已经在 origin/main，报警过期，${options.dryRun ? "真跑时会自动清掉" : "自动清掉"}（${existing.summary ?? existing.kind}）。`);
    if (!options.dryRun) rmSync(path.join(dir, "land-alert.json"), { force: true });
    existing = null;
  }
  if (!options.dryRun) retryAlerts(dir, { env, landed: (batch) => alertBatchLanded(batch, root), log });
  if (existing) {
    openAlertRound(dir, existing, { now: now(), dryRun: options.dryRun, log, ...(wake ? { wake } : {}) });
    if (!options.dryRun) return 0;
  }
  for (const [name, file] of [["mq:land", "fuyu-land.lock"], ["mq:verify", "fuyu-verify.lock"], ["autoland", "fuyu-autoland.lock"]]) {
    const holder = holderAlive(path.join(common, file), isAlive);
    if (holder && options.dryRun) log(`[autoland] 本机已有 ${name} 在跑（pid ${holder.pid}），真跑时这一轮不动；--dry-run 接着往下看。`);
    else if (holder) {
      log(`[autoland] 本机已有 ${name} 在跑（pid ${holder.pid}），这一轮不动。`);
      return 0;
    }
  }
  const branch = tryGit(["rev-parse", "--abbrev-ref", "HEAD"], root).out.trim();
  if (branch !== INTEGRATION_BRANCH) {
    log(`[autoland] 主工作区不在 ${INTEGRATION_BRANCH} 上（${branch}），不动。`);
    return 0;
  }
  if (!options.dryRun) tryGit(["fetch", "origin", INTEGRATION_BRANCH, "--quiet"], root);
  const tip = tryGit(["rev-parse", "HEAD"], root).out.trim();
  const commits = pendingBatch(root, tip);
  const head = batchTarget(root, commits, tip);
  const kind = head ? batchKind(changedFiles(root, head), { hostService: (file) => declaresHostService(root, head, file) }) : null;
  const due = batchDue(commits.filter((commit) => !commit.logOnly), options, now(), kind);
  log(`[autoland] ${due.reason}`);
  if (!due.due) return 0;
  const target = head;
  const short = target.slice(0, 9);
  const hold = v3Hold(existsSync(path.join(root, V3_PROGRESS)) ? readFileSync(path.join(root, V3_PROGRESS), "utf8") : "");
  if (hold) {
    log(`[autoland] ${V3_PROGRESS}「当前状态」写着「${hold}」，这一批先不推。`);
    if (!options.dryRun) {
      const stateFile = path.join(dir, "autoland-state.json");
      const key = `${hold}@${short}`;
      let state = {};
      try {
        state = JSON.parse(readFileSync(stateFile, "utf8"));
      } catch {
        state = {};
      }
      if (state.holdKey !== key) {
        selfcheck(dir, `v3-progress 写着「${hold}」，${commits.length} 个提交（到 ${short}）没推`);
        notifyUser("浮屿 autoland", `v3-progress 写着「${hold}」，这一批先不推`, { platform });
        mkdirSync(dir, { recursive: true });
        writeFileSync(stateFile, JSON.stringify({ ...state, holdKey: key }));
      }
    }
    return 0;
  }
  let release = null;
  try {
    release = openReleasePr(openPrHeads());
  } catch (error) {
    log(`[autoland] 查不到开着的 PR（${`${error.stderr ?? error.message}`.trim().split("\n")[0]}），这一轮不动，免得碰上发版。`);
    return 0;
  }
  if (release) {
    log(`[autoland] 发版 PR #${release.number}（${release.headRefName}）还开着，这一轮不推，免得它预先打的包作废。`);
    return 0;
  }
  const gated = kind.gatedFiles.length > 0;
  const steps = [
    ...(kind.verify ? [["verify", short]] : []),
    ...(kind.review || gated ? [] : [["land", "--yes", ...(kind.verify ? [] : ["--unverified"]), ...(options.peerOffline ? ["--peer-offline"] : []), "--upto", short], ["wait"]]),
  ];
  const named = (files) => `${files.slice(0, 5).join("、")}${files.length > 5 ? " …" : ""}`;
  log(`[autoland] 这一批 ${commits.length} 个提交，到 ${short}：${gated ? `要总管审（${named(kind.gatedFiles)}），先挂报警，验过也不推` : kind.review ? `碰了受保护路径（${named(kind.protectedFiles)}），开始验证时叫推手审 diff，验过也不推` : kind.verify ? "改了 Rust，先验再推" : "常规改动，直接推"}`);
  for (const step of steps) log(`  pnpm mq:${step.join(" ")}`);
  if (options.dryRun) return 0;
  const lock = takeLandLock({ file: path.join(common, "fuyu-autoland.lock"), isAlive });
  if (!lock.ok) {
    log(`[autoland] 本机已有 autoland 在跑（pid ${lock.holder?.pid ?? "?"}），这一轮不动。`);
    return 0;
  }
  const started = now();
  const logsDir = path.join(dir, "autoland-logs");
  mkdirSync(logsDir, { recursive: true });
  const logFile = path.join(logsDir, `${new Date(started).toISOString().replace(/[:.]/g, "-")}-${short}.log`);
  const minutes = (ms) => Math.max(0, Math.round(ms / 60_000));
  const row = (fields) => landLogRow({ date: new Date(started).toISOString().slice(0, 10), machine: platform === "darwin" ? "Mac" : platform === "win32" ? "Windows" : platform, commits: commits.length, waitMinutes: due.ageMinutes, verifyRounds: kind.verify ? 1 : 0, ...fields });
  const fail = (summary, extra = {}) => {
    appendLandLog(root, row({ pr: extra.pr ?? null, tookMinutes: minutes(now() - started), fault: `${summary}${extra.failed?.length ? `：${extra.failed.join("、")}` : ""}；这一批到 ${short}，日志 ${logFile}` }));
    alert(dir, { kind: extra.kind ?? "failed", summary, batch: target, commits: commits.length, log: logFile, ...extra }, { log });
    return 1;
  };
  const startedAt = new Date(started).toISOString();
  const askGm = (summary, extra = {}) => alert(dir, { kind: "manual", summary, batch: target, commits: commits.length, log: logFile, failed: [], files: [...new Set([...kind.gatedFiles, ...kind.protectedFiles])], startedAt, waitMinutes: due.ageMinutes, ...extra }, { log });
  if (gated) askGm(`等总管审：这一批到 ${short}，把提交号发总管，拿到上限再推（正在验证）`);
  if (kind.review) {
    review(dir, { summary: `这一批碰了受保护路径，开始验证 ${short}，请先审 diff`, batch: target, base: `origin/${INTEGRATION_BRANCH}`, commits: commits.length, files: kind.protectedFiles, startedAt, waitMinutes: due.ageMinutes, log: logFile }, { log });
  }
  const keepUp = configuredPeer(root) ? setInterval(() => void run(root, ["peer"], path.join(logsDir, "peer.log"), STEP_TIMEOUT_MS.peer), INTERVAL_MINUTES * 60_000) : null;
  try {
    let pr = null;
    for (const [name, ...args] of steps) {
      const result = await run(root, [name, ...args], logFile, STEP_TIMEOUT_MS[name]);
      pr = mergedPr(result.output) ?? pr ?? (Number(result.output.match(/PR #(\d+)/)?.[1]) || null);
      if (result.code === 0) continue;
      if (result.stuck) return fail(`mq:${name} 卡住超过 ${minutes(STEP_TIMEOUT_MS[name])} 分钟`, { pr, failed: [name] });
      if (name === "verify") return fail(`mq:verify ${short} 没过`, { failed: [...new Set((result.output.match(/还差：([^；\n]+)/)?.[1] ?? "verify").split("、"))] });
      if (name === "land") return fail("mq:land 没推上去（冲突或推前检查没过）", { pr, failed: ["land"] });
      const checks = failedChecks(result.output);
      return fail(checks.length ? "PR 的 CI 没过" : "mq:wait 没等到合入（冲突、被关或超时）", { pr, failed: checks.length ? checks : ["wait"] });
    }
    if (gated) {
      askGm(`等总管审：${short} 已验过，拿到上限再推`, { verifyMinutes: minutes(now() - started) });
      return 0;
    }
    if (kind.review) {
      alert(dir, { kind: "review", summary: `这一批碰了受保护路径，${short} 已验过，等推手审 diff 后推`, batch: target, commits: commits.length, log: logFile, failed: [], files: kind.protectedFiles, startedAt, waitMinutes: due.ageMinutes, verifyMinutes: minutes(now() - started) }, { log });
      return 0;
    }
    const output = readFileSync(logFile, "utf8");
    const kept = closeIssues(root, mergedIssues(output), log);
    if (kept.length) {
      selfcheck(dir, `PR #${pr ?? "?"} 合入；issue ${kept.map((n) => `#${n}`).join("、")} 作者还没写完成回复，没关`);
      notifyUser("浮屿 autoland", `PR #${pr ?? "?"} 合入，${kept.length} 个 issue 待回复后关闭`, { platform });
    }
    const wrote = appendLandLog(root, row({ pr, tookMinutes: minutes(now() - started), fault: kept.length ? `无（issue ${kept.map((n) => `#${n}`).join("、")} 没写完成回复，没关）` : "无" }));
    log(`[autoland] PR #${pr ?? "?"} 已合入，land-log 记了一行${wrote && commitLandLog(root) ? "并单独提交（只带这个文件，跟下一批一起推）" : "（没提交，跟下一批一起带）"}。`);
    return 0;
  } finally {
    clearInterval(keepUp);
    lock.release();
  }
}

export async function autolandCommand(args) {
  if (args[0] === "--hold" || args[0] === "--resume") return holdCommand(args);
  const options = autolandRequest(args);
  if (options.error) {
    console.error(`[autoland] ${options.error}`);
    return 1;
  }
  if (!options.uninstall && followsPeer(ROOT) && (options.install || !options.peerOffline)) {
    console.error(`[autoland] ${ONE_EXIT}`);
    return 1;
  }
  if (options.install || options.uninstall) {
    const result = options.install ? installSchedule({ root: ROOT, dir: dispatchDir() }) : uninstallSchedule();
    console.log(result.ok ? `[autoland] 已${options.install ? `装上每 ${INTERVAL_MINUTES} 分钟一次的定时任务` : "去掉定时任务"}：${result.where}` : `[autoland] 没${options.install ? "装" : "去"}成：${result.why}`);
    return result.ok ? 0 : 1;
  }
  return autoland(options);
}
