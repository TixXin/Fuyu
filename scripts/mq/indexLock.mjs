import { existsSync } from "node:fs";
import path from "node:path";
import { INTEGRATION_BRANCH, git, tryGit } from "./settings.mjs";

export const LOCK_ERROR = /index\.lock/i;
export const LOCK_WAIT = { tries: 60, ms: 500 };
const REF_LOCK_TRIES = 10;

export function pause(ms) {
  Atomics.wait(new Int32Array(new SharedArrayBuffer(4)), 0, 0, ms);
}

function lockFile(cwd, name = "index.lock") {
  return path.resolve(cwd, git(["rev-parse", "--git-path", name], cwd));
}

export const refLocks = (cwd) => ["HEAD.lock", `refs/heads/${INTEGRATION_BRANCH}.lock`].map((name) => lockFile(cwd, name));

export function heldMain(cwd) {
  const files = refLocks(cwd);
  const held = () => files.find((file) => existsSync(file));
  for (let i = 0; i < REF_LOCK_TRIES && held(); i += 1) pause(LOCK_WAIT.ms);
  return held();
}

export function whyMainStays(cwd, head, said = "") {
  const lock = heldMain(cwd);
  if (tryGit(["rev-parse", "HEAD"], cwd).out !== head) return { ok: false, moved: true };
  if (lock) return { ok: false, failed: `${lock} 一直在，${INTEGRATION_BRANCH} 动不了。多半是断电或强杀留下的：确认没有 git 在跑，再删掉它` };
  return said ? { ok: false, failed: said } : null;
}

export function waitForIndex(cwd, { tries, ms } = LOCK_WAIT) {
  const file = lockFile(cwd);
  for (let i = 0; i < tries && existsSync(file); i += 1) pause(ms);
  return !existsSync(file);
}

export function retryOnLock(run, { tries, ms } = LOCK_WAIT) {
  let result = run();
  for (let i = 0; i < tries && !result.ok && LOCK_ERROR.test(result.out); i += 1) {
    pause(ms);
    result = run();
  }
  return result;
}
