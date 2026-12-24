import { execFileSync } from "node:child_process";
import { existsSync, mkdirSync, readFileSync, realpathSync, rmSync, writeFileSync } from "node:fs";
import path from "node:path";
import { RUST_WORKSPACES } from "../check/rust-roots.mjs";
import { alive } from "../heavy/queue.mjs";
import { whyHalted } from "./headState.mjs";
import { pause, retryOnLock, waitForIndex } from "./indexLock.mjs";
import { INTEGRATION_BRANCH, git, tryGit } from "./settings.mjs";

const CARGO_LOCKS = RUST_WORKSPACES.map((workspace) => workspace.lock);
const LOCK_WAIT = { tries: 60, ms: 5000 };
const SHOWN = 20;

const list = (out) => out.split("\0").filter(Boolean);

export function originCheckout(clone) {
  const url = tryGit(["remote", "get-url", "origin"], clone).out;
  const dir = url && path.resolve(clone, url.replace(/^file:\/\//, ""));
  if (!dir || !existsSync(path.join(dir, ".git"))) return null;
  return realpathSync(dir);
}

function takeLock(main, clone, { tries, ms }) {
  const dir = path.join(main, ".git", "fuyu-bring.lock");
  const who = path.join(dir, "who");
  for (let attempt = 0; attempt <= tries; attempt += 1) {
    try {
      mkdirSync(dir);
      writeFileSync(who, `${clone} ${process.pid}`);
      return { release: () => rmSync(dir, { recursive: true, force: true }) };
    } catch (error) {
      if (error.code !== "EEXIST") throw error;
    }
    const holder = existsSync(who) ? readFileSync(who, "utf8").trim() : "";
    const pid = Number(holder.split(" ").at(-1));
    if (pid && !alive(pid)) rmSync(dir, { recursive: true, force: true });
    else if (attempt < tries) pause(ms);
    else return { holder };
  }
  return { holder: "" };
}

function busyFiles(main, files) {
  const touched = new Set(files);
  const status = execFileSync("git", ["status", "--porcelain", "-z", "--no-renames", "--untracked-files=all"], { cwd: main, encoding: "utf8", maxBuffer: 1 << 28 });
  return list(status).map((entry) => entry.slice(3)).filter((file) => touched.has(file));
}

function refuse(code, message) {
  console.error(`[bring] ${message}`);
  return code;
}

function move(clone, main, dryRun) {
  const halted = whyHalted(main);
  if (halted) return refuse(2, `${halted}。没有搬。`);
  const fetched = tryGit(["fetch", "--quiet", main, INTEGRATION_BRANCH], clone);
  if (!fetched.ok) return refuse(1, `拿不到主工作区的最新提交：${fetched.out.trim()}`);
  const base = git(["rev-parse", "FETCH_HEAD"], clone);
  const head = git(["rev-parse", "HEAD"], clone);
  if (base === head) {
    console.log("[bring] 没有要搬的提交。");
    return 0;
  }
  if (!tryGit(["merge-base", "--is-ancestor", base, head], clone).ok) {
    const merges = git(["rev-list", "--merges", "--count", `${base}..${head}`], clone) !== "0";
    const how = merges ? `git pull --no-rebase origin ${INTEGRATION_BRANCH}（克隆里有合并提交，--rebase 会拆掉它、换掉并进来的提交号）` : `git pull --rebase origin ${INTEGRATION_BRANCH}`;
    return refuse(3, `主工作区有新提交。在克隆里跑 ${how}，解决冲突、重新验证后再搬。`);
  }
  const files = list(git(["diff", "--no-renames", "--name-only", "-z", base, head], clone));
  const busy = busyFiles(main, files);
  const rewritten = busy.filter((file) => CARGO_LOCKS.includes(file) && tryGit(["cat-file", "-e", `HEAD:${file}`], main).ok);
  const blocking = busy.filter((file) => !rewritten.includes(file));
  if (blocking.length) {
    return refuse(4, `这些文件在主工作区有别人没提交的改动，等它提交了再搬：\n${blocking.slice(0, SHOWN).map((file) => `  ${file}`).join("\n")}`);
  }
  const subjects = git(["log", "--reverse", "--format=%h %s", `${base}..${head}`], clone);
  if (dryRun) {
    console.log(`[bring] 会搬这些提交：\n${subjects}`);
    return 0;
  }
  const taken = tryGit(["fetch", "--quiet", clone, head], main);
  if (!taken.ok) return refuse(1, `主工作区取不到克隆里的提交：${taken.out.trim()}`);
  if (!waitForIndex(main)) return refuse(75, "主工作区的 git 索引一直被占着，过一分钟再试。");
  for (const lock of rewritten) writeFileSync(path.join(main, lock), `${git(["show", `HEAD:${lock}`], main)}\n`);
  const forward = retryOnLock(() => tryGit(["merge", "--ff-only", "--quiet", head], main));
  if (!forward.ok) return refuse(3, `主工作区刚有变化，没有搬，重跑一次：${forward.out.trim()}`);
  tryGit(["fetch", "--quiet", "origin"], clone);
  console.log(`[bring] 已搬回，提交号不变：\n${subjects}`);
  return 0;
}

export function bring(args = [], { cwd = process.cwd(), wait = LOCK_WAIT } = {}) {
  const dir = args.find((arg) => !arg.startsWith("-"));
  const top = tryGit(["rev-parse", "--show-toplevel"], dir ? path.resolve(cwd, dir) : cwd);
  if (!top.ok) return refuse(2, "要在独立克隆里跑，或把克隆目录写成参数。");
  const clone = realpathSync(top.out);
  const main = originCheckout(clone);
  if (!main || main === clone) return refuse(2, "这里不是从主工作区克隆出来的目录（origin 要指向主工作区）。");
  if (git(["status", "--porcelain"], clone)) return refuse(1, "克隆里还有没提交的改动，先提交。");
  const lock = takeLock(main, clone, wait);
  if (!lock.release) return refuse(75, `别的克隆正在搬（${lock.holder || "看不出是谁"}），过一分钟再试。`);
  try {
    return move(clone, main, args.includes("--dry-run"));
  } finally {
    lock.release();
  }
}
