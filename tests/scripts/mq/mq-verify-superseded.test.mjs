import assert from "node:assert/strict";
import { execFileSync, spawn } from "node:child_process";
import { existsSync, mkdirSync, mkdtempSync, readFileSync, realpathSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import path from "node:path";
import { setTimeout as delay } from "node:timers/promises";
import { fileURLToPath } from "node:url";
import test from "node:test";
import { alive } from "../../../scripts/heavy/queue.mjs";
import { VERIFY_SUPERSEDED_EXIT, verifyLockFile, verifyWaitersDir, waitForVerifyLock } from "../../../scripts/mq/verifyLock.mjs";

const MQ = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "../../../scripts/mq/mq.mjs");
const FULL = ["verify", "regression", "exe", "ci"];
const cleanEnv = () => Object.fromEntries(Object.entries(process.env).filter(([name]) => !name.startsWith("GIT_")));
const git = (args, cwd) => execFileSync("git", ["-c", "user.email=t@t", "-c", "user.name=t", ...args], { cwd, env: cleanEnv(), encoding: "utf8", stdio: ["ignore", "pipe", "pipe"] }).trim();

function makeRepo() {
  const root = realpathSync(mkdtempSync(path.join(tmpdir(), "mq-verify-superseded-")));
  git(["init", "-q", "-b", "main"], root);
  const commit = (name) => {
    writeFileSync(path.join(root, `${name}.txt`), name);
    git(["add", `${name}.txt`], root);
    git(["commit", "-q", "-m", name], root);
    return git(["rev-parse", "HEAD"], root);
  };
  const base = commit("base");
  const old = commit("old");
  const tip = commit("tip");
  git(["checkout", "-q", "-b", "side", base], root);
  const side = commit("side");
  git(["checkout", "-q", "main"], root);
  assert.equal(path.resolve(git(["rev-parse", "--show-toplevel"], root)), root, "git points at the temporary repo");
  const file = verifyLockFile(path.join(root, ".git"));
  return { root, file, old, tip, side, cleanup: () => rmSync(root, { recursive: true, force: true }) };
}

const queueAs = (file, entry) => {
  mkdirSync(verifyWaitersDir(file), { recursive: true });
  writeFileSync(path.join(verifyWaitersDir(file), `${entry.pid}.json`), JSON.stringify({ steps: FULL, since: Date.now(), ...entry }));
};

function runVerify(root, sha) {
  const child = spawn(process.execPath, [MQ, "verify", sha], { cwd: root, env: cleanEnv(), stdio: ["ignore", "pipe", "pipe"] });
  let output = "";
  child.stdout.on("data", (chunk) => (output += chunk));
  child.stderr.on("data", (chunk) => (output += chunk));
  const done = new Promise((resolve) => child.on("close", (code) => resolve({ code, output })));
  return { child, done, output: () => output };
}

async function until(check, ms = 10_000) {
  const end = Date.now() + ms;
  while (!check()) {
    if (Date.now() > end) throw new Error("timed out");
    await delay(50);
  }
}

test("mq:verify on an older commit queues behind a running verify, then exits with code 3 once its turn comes and a queued descendant covers it", async () => {
  const repo = makeRepo();
  try {
    const holder = JSON.stringify({ pid: process.pid, sha: repo.side, since: Date.now() });
    writeFileSync(repo.file, holder);
    queueAs(repo.file, { pid: process.pid, sha: repo.tip });
    const run = runVerify(repo.root, repo.old);
    await until(() => existsSync(path.join(verifyWaitersDir(repo.file), `${run.child.pid}.json`)));
    assert.equal(run.child.exitCode, null, "it waits while another verify holds the lock");
    assert.match(run.output(), /没法先做机械检查/, "a repo without origin/main says so and still queues");
    assert.equal(readFileSync(repo.file, "utf8"), holder, "the running verify's lock is left alone");
    rmSync(repo.file);
    const { code, output } = await run.done;
    assert.equal(code, VERIFY_SUPERSEDED_EXIT);
    assert.notEqual(code, 1, "superseded is told apart from a failed verify");
    assert.ok(output.includes(`${repo.old.slice(0, 9)} 已被 ${repo.tip.slice(0, 9)} 取代`), output);
    assert.equal(existsSync(repo.file), false, "it never took the lock");
    assert.equal(existsSync(path.join(verifyWaitersDir(repo.file), `${run.child.pid}.json`)), false);
  } finally {
    repo.cleanup();
  }
});

test("only a queued commit that has the older one as an ancestor supersedes it, judged by git merge-base", async () => {
  const repo = makeRepo();
  try {
    const isDescendant = (other) => {
      try {
        git(["merge-base", "--is-ancestor", repo.old, other], repo.root);
        return true;
      } catch {
        return false;
      }
    };
    const wait = () => waitForVerifyLock({ file: repo.file, sha: repo.old, pid: 999_999, steps: FULL, elapsed: String, log: () => {}, isAlive: alive, isDescendant, sleep: () => assert.fail("the lock is free") });
    queueAs(repo.file, { pid: process.pid, sha: repo.side });
    const release = await wait();
    assert.equal(typeof release, "function", "a commit on another branch does not supersede it");
    release();
    queueAs(repo.file, { pid: process.pid, sha: repo.tip });
    assert.deepEqual(await wait(), { supersededBy: repo.tip });
  } finally {
    repo.cleanup();
  }
});
