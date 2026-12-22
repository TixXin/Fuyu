import { spawnSync } from "node:child_process";
import { createHash } from "node:crypto";
import { mkdirSync, readFileSync, renameSync, rmSync, statSync, writeFileSync } from "node:fs";
import path from "node:path";
import { alive, queueDir, sleepSync } from "./queue.mjs";
import { sshOptions } from "./ssh-options.mjs";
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
  sshArgs = sshOptions(),
}) {
  const lockPath = pushLockPath(remote, env);
  const release = acquirePushLock(lockPath, { host, isAlive, now, sleep, log, pollMs });
  try {
    const args = ["push", "--quiet", "--no-verify"];
    if (receivePack) args.push(`--receive-pack=${receivePack}`);
    args.push(remote, `${sha}:${ref}`, ...alsoRefs);
    return spawnSync("git", args, {
      cwd,
      env: { ...env, GIT_SSH_COMMAND: env.GIT_SSH_COMMAND || ["ssh", ...sshArgs].join(" ") },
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
