import { execFileSync, spawnSync } from "node:child_process";
import { createHash } from "node:crypto";
import { copyFileSync, existsSync, mkdirSync, mkdtempSync, readFileSync, renameSync, rmSync, statSync, writeFileSync } from "node:fs";
import os from "node:os";
import path from "node:path";
import { fileURLToPath } from "node:url";
import { alive, queueDir, sleepSync } from "./queue.mjs";
import { classifyJob, DEFAULT_LIGHT_WORKTREES } from "./resources.mjs";
import { TARGET_ROOT_ENV } from "../build/build-dirs.mjs";

const HERE = path.dirname(fileURLToPath(import.meta.url));
export const REMOTE_ENV = "FUYU_HEAVY_REMOTE";
export const IDLE_TIMEOUT_ENV = "FUYU_HEAVY_IDLE_TIMEOUT_SEC";
export const DEFAULT_IDLE_TIMEOUT_SEC = 600;
export const LOCAL_TESTS_ENV = "FUYU_HEAVY_LOCAL_TESTS";
export const PREPUSHED_SHA_ENV = "FUYU_HEAVY_SHA";
const DEFAULT_ROOT = "C:/fuyu-runner";
const DEFAULT_WORKTREES = 3;
const LOCAL_ONLY = new Set(["FUYU_HEAVY", REMOTE_ENV, LOCAL_TESTS_ENV, PREPUSHED_SHA_ENV, "FUYU_HEAVY_DIR", "FUYU_HEAVY_REMOTE_CONFIG", TARGET_ROOT_ENV]);
const HOST = /^[A-Za-z0-9][A-Za-z0-9_.@-]*$/;
const PATIENCE_MS = 30 * 60_000;
const SHELL_TESTS = /(^|[\s;&|(`])(node(\s+--?[\w-]+(=\S+)?)*\s+--test\b|pnpm(\s+-[-\w]+(\s+(?!-)\S+)?)*\s+(run\s+)?(test|check|lint)(?=$|[\s;&|)])|(\S*[\\/])?tsc(?=$|[\s;&|)]))/;
const TEST_SCRIPTS = /(^|[\s"'])(\S*[\\/])?scripts[\\/]regression[\\/](run-regression\.mjs\b|test-changed\.mjs\s+--plan\b)/;
export const SSH = ["-o", "BatchMode=yes", "-o", "ConnectTimeout=6", "-o", "ServerAliveInterval=15", "-o", "ServerAliveCountMax=4"];

export function remoteIdleTimeoutSec(env = process.env, read = (file) => readFileSync(file, "utf8")) {
  const fromEnv = env[IDLE_TIMEOUT_ENV]?.trim();
  if (fromEnv !== undefined && fromEnv !== "") {
    const parsed = Number(fromEnv);
    if (Number.isInteger(parsed) && parsed >= 0) return parsed;
  }
  try {
    const saved = JSON.parse(read(configFile(env))) ?? {};
    if (Number.isInteger(saved.idleTimeoutSec) && saved.idleTimeoutSec >= 0) return saved.idleTimeoutSec;
  } catch {}
  return DEFAULT_IDLE_TIMEOUT_SEC;
}

export function configFile(env = process.env) {
  return env.FUYU_HEAVY_REMOTE_CONFIG || path.join(os.homedir(), ".config", "fuyu-heavy", "remote.json");
}

export function isTestCommand(text) {
  const command = String(text ?? "");
  return SHELL_TESTS.test(command) || TEST_SCRIPTS.test(command);
}

export function remoteConfig(env = process.env, read = (file) => readFileSync(file, "utf8"), { tests = false } = {}) {
  const set = env[REMOTE_ENV]?.trim();
  const off = set === "off" || set === "0";
  if (process.platform === "win32" || (tests ? env[LOCAL_TESTS_ENV] === "1" : off)) return null;
  let saved = {};
  try {
    saved = JSON.parse(read(configFile(env))) ?? {};
  } catch {
    saved = {};
  }
  const named = off ? "" : set;
  if (saved.enabled === false && !named) return null;
  const host = named || saved.host;
  if (typeof host !== "string" || !HOST.test(host)) return null;
  const root = typeof saved.root === "string" && /^[A-Za-z]:[\\/][^'"`$]*$/.test(saved.root) ? saved.root.replace(/\\/g, "/").replace(/\/+$/, "") : DEFAULT_ROOT;
  const worktrees = Number.isInteger(saved.worktrees) && saved.worktrees > 0 && saved.worktrees <= 16 ? saved.worktrees : DEFAULT_WORKTREES;
  const fallback = saved.fallback === "local" ? "local" : "fail";
  const result = { host, root, worktrees, fallback };
  if (Number.isInteger(saved.lightWorktrees) && saved.lightWorktrees >= 0 && saved.lightWorktrees <= 16) {
    result.lightWorktrees = saved.lightWorktrees;
  }
  if (saved.mode === "hybrid" || saved.mode === "remote-only") result.mode = saved.mode;
  if (typeof saved.maxLocalLoad === "number" && saved.maxLocalLoad > 0) result.maxLocalLoad = saved.maxLocalLoad;
  if (Number.isInteger(saved.maxLocalJobs) && saved.maxLocalJobs > 0 && saved.maxLocalJobs <= 8) result.maxLocalJobs = saved.maxLocalJobs;
  return result;
}

export function forwardedEnv(env) {
  return Object.fromEntries(
    Object.entries(env).filter(([name, value]) => name.startsWith("FUYU_") && !LOCAL_ONLY.has(name) && typeof value === "string"),
  );
}

export function psLiteral(text) {
  return `'${String(text).replace(/['\u2018\u2019\u201a\u201b]/g, "$&$&")}'`;
}

export function jobScript(params, body) {
  return `$p = ConvertFrom-Json ${psLiteral(JSON.stringify(params))}\n${String(body).replace(/\uFEFF/g, "")}`;
}

export function encodedCommand(script) {
  const encoded = Buffer.from(script, "utf8").toString("base64");
  return `[Console]::OutputEncoding=[Text.Encoding]::UTF8; & ([scriptblock]::Create([Text.Encoding]::UTF8.GetString([Convert]::FromBase64String('${encoded}'))))`;
}

export function jobId(now = Date.now(), pid = process.pid) {
  return `${now.toString(36)}-${pid}`;
}

function git(cwd, args, env = process.env) {
  return execFileSync("git", args, { cwd, env, encoding: "utf8", stdio: ["ignore", "pipe", "pipe"] }).trim();
}

export function snapshotCommit(cwd) {
  const head = git(cwd, ["rev-parse", "HEAD"]);
  const index = path.resolve(cwd, git(cwd, ["rev-parse", "--git-path", "index"]));
  const dir = mkdtempSync(path.join(os.tmpdir(), "fuyu-heavy-"));
  const temp = path.join(dir, "index");
  try {
    if (existsSync(index)) copyFileSync(index, temp);
    const env = { ...process.env, GIT_INDEX_FILE: temp };
    git(cwd, ["add", "-A", ":/"], env);
    const tree = git(cwd, ["write-tree"], env);
    if (tree === git(cwd, ["rev-parse", "HEAD^{tree}"])) return { sha: head, dirty: false };
    return { sha: git(cwd, ["commit-tree", tree, "-p", head, "-m", "heavy: uncommitted changes"]), dirty: true };
  } finally {
    rmSync(dir, { recursive: true, force: true });
  }
}

function ssh(config, script, stdio) {
  return spawnSync("ssh", ["-n", ...SSH, config.host, encodedCommand(script)], { stdio, encoding: stdio === "inherit" ? undefined : "utf8" });
}

export async function followJob({
  follow,
  status,
  cancel,
  stopped = () => false,
  wait,
  now = Date.now,
  log = console.log,
  host = "remote",
  where = "",
  patience = PATIENCE_MS,
  idleTimeout = DEFAULT_IDLE_TIMEOUT_SEC * 1000,
}) {
  let offset = 0;
  let lostAt = null;
  let lastOutputAt = now();
  let delay = 2000;
  for (;;) {
    if (stopped()) {
      await cancel();
      log(`[heavy:remote] 已取消，${host} 上的任务一并结束。`);
      return 130;
    }
    const streamed = await follow(offset);
    if (streamed.bytes > 0) {
      offset += streamed.bytes;
      lastOutputAt = now();
    }
    if (stopped()) continue;
    const state = await status();
    if (!state) {
      lostAt ??= now();
      if (now() - lostAt > patience) {
        log(`[heavy:remote] 连不上 ${host} 已超过 ${Math.round(patience / 60_000)} 分钟，不再等。任务还在那边跑，日志在 ${where}`);
        return 1;
      }
      if (delay === 2000) log(`[heavy:remote] 和 ${host} 的连接断了，任务在那边接着跑，等网络恢复后接着输出…`);
      await wait(delay);
      delay = Math.min(delay * 2, 30_000);
      continue;
    }
    if (lostAt !== null) {
      log(`[heavy:remote] 重新连上 ${host}（断了 ${Math.round((now() - lostAt) / 1000)} 秒），从断开处接着输出。`);
      lostAt = null;
    }
    delay = 2000;
    if (state.done && streamed.code === 0) return state.code ?? 1;
    if (!state.done && state.started && !state.alive) {
      log(`[heavy:remote] ${host} 上的任务没写退出码就停了，日志在 ${where}`);
      return 1;
    }
    if (idleTimeout > 0 && !state.done && state.alive && (streamed.code === 4 || now() - lastOutputAt >= idleTimeout)) {
      await cancel();
      log(`[heavy:remote] 超过 ${Math.round(idleTimeout / 1000)} 秒无输出，已中止 ${host} 上的任务并释放槽位，日志在 ${where}`);
      return 124;
    }
    if (streamed.code !== 0) await wait(1000);
  }
}

function bringBack(cwd, config, id, log) {
  const dir = mkdtempSync(path.join(os.tmpdir(), "fuyu-heavy-out-"));
  const patch = path.join(dir, `${id}.patch`);
  const copied = spawnSync("scp", ["-q", ...SSH, `${config.host}:${config.root}/out/${id}.patch`, patch], { stdio: ["ignore", "ignore", "pipe"], encoding: "utf8" });
  if (copied.status !== 0 || !existsSync(patch)) {
    rmSync(dir, { recursive: true, force: true });
    return;
  }
  if (statSync(patch).size === 0) {
    rmSync(dir, { recursive: true, force: true });
    return;
  }
  const top = git(cwd, ["rev-parse", "--show-toplevel"]);
  const files = spawnSync("git", ["apply", "--numstat", patch], { cwd: top, encoding: "utf8" }).stdout.trim().split("\n").filter(Boolean).map((line) => line.split("\t").pop());
  const applied = spawnSync("git", ["apply", "--binary", "--whitespace=nowarn", patch], { cwd: top, encoding: "utf8" });
  if (applied.status === 0) {
    log(`[heavy:remote] 远程改了 ${files.length} 个文件，已同步回本机：${files.slice(0, 8).join("、")}${files.length > 8 ? " …" : ""}`);
    rmSync(dir, { recursive: true, force: true });
    return;
  }
  log(`[heavy:remote] 远程改了 ${files.length} 个文件，但和本机现在的文件对不上，没有同步。补丁留在 ${patch}，可以 git apply --3way 手动合。`);
  log(applied.stderr.trim());
}

const PUSH_LOCK_UNCLAIMED_MS = 30_000;
const PUSH_LOCK_NOTE_MS = 30_000;

export function pushLockPath(remote, env = process.env) {
  const key = createHash("sha256").update(remote).digest("hex").slice(0, 16);
  return path.join(queueDir(env), "remote-push", `${key}.lock`);
}

function readLockOwner(ownerFile) {
  try {
    return JSON.parse(readFileSync(ownerFile, "utf8"));
  } catch {
    return null;
  }
}

function tryReclaimPushLock(lockPath, { isAlive, now, pid }) {
  const owner = readLockOwner(path.join(lockPath, "owner.json"));
  let stale = false;
  if (owner) {
    stale = !isAlive(owner.pid);
  } else {
    try {
      stale = now() - statSync(lockPath).mtimeMs > PUSH_LOCK_UNCLAIMED_MS;
    } catch {
      return;
    }
  }
  if (!stale) return;
  const trash = `${lockPath}.stale-${pid}-${now()}-${Math.random().toString(36).slice(2, 8)}`;
  try {
    renameSync(lockPath, trash);
    rmSync(trash, { recursive: true, force: true, maxRetries: 10, retryDelay: 15 });
  } catch {}
}

function releasePushLock(lockPath, token) {
  const owner = readLockOwner(path.join(lockPath, "owner.json"));
  if (owner && owner.token !== token) return;
  try {
    rmSync(lockPath, { recursive: true, force: true, maxRetries: 20, retryDelay: 15 });
  } catch {}
}

export function acquirePushLock(lockPath, {
  host = "remote",
  isAlive = alive,
  now = Date.now,
  sleep = sleepSync,
  log = console.log,
  pollMs = 50,
  pid = process.pid,
} = {}) {
  mkdirSync(path.dirname(lockPath), { recursive: true });
  const ownerFile = path.join(lockPath, "owner.json");
  const token = `${pid}-${now()}-${Math.random().toString(36).slice(2, 10)}`;
  let noted = 0;
  for (;;) {
    try {
      mkdirSync(lockPath);
      writeFileSync(ownerFile, JSON.stringify({ pid, token, since: now() }));
      return () => releasePushLock(lockPath, token);
    } catch (error) {
      if (error?.code !== "EEXIST") throw error;
    }
    tryReclaimPushLock(lockPath, { isAlive, now, pid });
    if (now() - noted >= PUSH_LOCK_NOTE_MS) {
      if (noted > 0) log(`[heavy:remote] 另一个任务正在向 ${host} 送代码，等它推完…`);
      noted = now();
    }
    sleep(pollMs);
  }
}

export function pushCommit({
  cwd,
  env = process.env,
  remote,
  sha,
  ref,
  host = remote,
  receivePack = "git receive-pack",
  log = console.log,
  isAlive = alive,
  now = Date.now,
  sleep = sleepSync,
  pollMs = 50,
  alsoRefs = [],
}) {
  const lockPath = pushLockPath(remote, env);
  const release = acquirePushLock(lockPath, { host, isAlive, now, sleep, log, pollMs });
  try {
    const args = ["push", "--quiet", "--no-verify"];
    if (receivePack) args.push(`--receive-pack=${receivePack}`);
    args.push(remote, `${sha}:${ref}`, ...alsoRefs);
    return spawnSync("git", args, {
      cwd,
      env: { ...env, GIT_SSH_COMMAND: env.GIT_SSH_COMMAND || ["ssh", ...SSH].join(" ") },
      stdio: ["ignore", "ignore", "pipe"],
      encoding: "utf8",
    });
  } finally {
    release();
  }
}

export function trackingRefspecs(cwd) {
  const found = spawnSync("git", ["rev-parse", "--verify", "--quiet", "refs/remotes/origin/main"], { cwd, encoding: "utf8" });
  const sha = found.status === 0 ? found.stdout.trim() : "";
  return sha ? [`+${sha}:refs/remotes/origin/main`] : [];
}

const readPs1 = (name) => readFileSync(path.join(HERE, name), "utf8").replace(/^\uFEFF/, "");

export function prepushCommit(sha, config, { cwd = process.cwd(), env = process.env, log = console.log } = {}) {
  const body = readPs1("remote-job.ps1");
  const origin = git(cwd, ["remote", "get-url", "origin"]);
  const prepared = ssh(config, jobScript({ step: "prepare", root: config.root, origin }, body), ["ignore", "pipe", "pipe"]);
  if (prepared.status !== 0) return false;
  const id = `verify-${jobId()}`;
  const pushed = pushCommit({ cwd, env, remote: `${config.host}:${config.root}/repo`, sha, ref: `refs/fuyu-jobs/${id}`, host: config.host, log, alsoRefs: trackingRefspecs(cwd) });
  return pushed.status === 0;
}

export function runRemote(argv, config, { cwd = process.cwd(), env = process.env, log = console.log } = {}) {
  const body = readPs1("remote-job.ps1");
  const origin = git(cwd, ["remote", "get-url", "origin"]);
  const prepushed = env[PREPUSHED_SHA_ENV]?.trim();
  const id = jobId();
  let snapshot;
  if (prepushed && /^[0-9a-f]{40}$/i.test(prepushed)) {
    snapshot = { sha: prepushed, dirty: false };
  } else {
    const prepared = ssh(config, jobScript({ step: "prepare", root: config.root, origin }, body), ["ignore", "pipe", "pipe"]);
    if (prepared.status !== 0) {
      const why = (prepared.stderr || prepared.stdout || "").trim().split("\n").slice(-2).join(" ");
      log(`[heavy:remote] 连不上 ${config.host}（${why || `ssh 退出码 ${prepared.status}`}）`);
      return null;
    }
    try {
      snapshot = snapshotCommit(cwd);
    } catch (error) {
      log(`[heavy:remote] 打包本机改动失败：${error.message}`);
      return null;
    }
    const pushed = pushCommit({ cwd, env, remote: `${config.host}:${config.root}/repo`, sha: snapshot.sha, ref: `refs/fuyu-jobs/${id}`, host: config.host, log, alsoRefs: trackingRefspecs(cwd) });
    if (pushed.status !== 0) {
      log(`[heavy:remote] 代码送不到 ${config.host}：${pushed.stderr.trim()}`);
      return null;
    }
  }
  const subdir = prepushed ? "" : git(cwd, ["rev-parse", "--show-prefix"]).replace(/\/$/, "");
  const splitAt = argv.indexOf("--");
  const innerCmd = splitAt === -1 ? argv : argv.slice(splitAt + 1);
  const job = classifyJob(innerCmd);
  const lightWorktrees = config.lightWorktrees ?? DEFAULT_LIGHT_WORKTREES;
  log(`[heavy:remote] 转到 ${config.host} ${job.pool === "light" && lightWorktrees > 0 ? "轻池" : "重池"}跑（${snapshot.sha.slice(0, 9)}${snapshot.dirty ? "，含没提交的改动" : ""}）；本机不编译。`);
  const started = Date.now();
  const idleTimeoutSec = remoteIdleTimeoutSec(env);
  const params = { step: "run", id, sha: snapshot.sha, argv, root: config.root, origin, worktrees: config.worktrees, lightWorktrees, pool: job.pool, subdir, idleTimeoutSec, env: forwardedEnv(env) };
  const local = mkdtempSync(path.join(os.tmpdir(), "fuyu-heavy-job-"));
  const script = path.join(local, `${id}.ps1`);
  const helpers = [readPs1("remote-lock.ps1"), readPs1("remote-target.ps1")].join("\n");
  writeFileSync(script, jobScript(params, `${helpers}\n${body}`), "utf8");
  const uploaded = spawnSync("scp", ["-q", ...SSH, script, `${config.host}:${config.root}/out/${id}.ps1`], { stdio: ["ignore", "ignore", "pipe"], encoding: "utf8" });
  rmSync(local, { recursive: true, force: true });
  const launched = uploaded.status === 0 ? ssh(config, jobScript({ step: "start", root: config.root, id }, body), ["ignore", "pipe", "pipe"]) : uploaded;
  if (launched.status !== 0) {
    log(`[heavy:remote] ${config.host} 上启动不了任务：${(launched.stderr || launched.stdout || "").trim().split("\n").slice(-2).join(" ")}`);
    return null;
  }
  const onSignal = () => {};
  process.on("SIGINT", onSignal);
  process.on("SIGTERM", onSignal);
  let followed;
  try {
    followed = spawnSync(
      process.execPath,
      [path.join(HERE, "remote-follow.mjs"), JSON.stringify({ host: config.host, root: config.root, id, idleTimeoutSec })],
      { stdio: "inherit" },
    );
  } finally {
    process.off("SIGINT", onSignal);
    process.off("SIGTERM", onSignal);
  }
  const code = followed.status ?? 1;
  if (code !== 130 && !prepushed) bringBack(cwd, config, id, log);
  log(`[heavy:remote] ${config.host} 上跑完，退出码 ${code}，用时 ${Math.round((Date.now() - started) / 1000)} 秒`);
  return code;
}
