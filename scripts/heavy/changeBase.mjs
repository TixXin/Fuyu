import { spawnSync } from "node:child_process";

export const CHANGE_BASE_ENV = "FUYU_CHANGE_BASE";
export const NO_BASE = "unknown";
const TRACKING = "refs/remotes/origin/main";

function git(cwd, args) {
  const result = spawnSync("git", args, { cwd, encoding: "utf8", maxBuffer: 64 * 1024 * 1024 });
  return result.status === 0 ? result.stdout.trim() : null;
}

const commitOf = (cwd, rev) => git(cwd, ["rev-parse", "--verify", "--quiet", `${rev}^{commit}`]);

export function ownBase(cwd = process.cwd(), env = process.env) {
  return env[CHANGE_BASE_ENV]?.trim() || commitOf(cwd, TRACKING) || NO_BASE;
}

export function baseRefspecs(base, ref) {
  return /^[0-9a-f]{40,64}$/.test(base ?? "") ? [`+${base}:${ref}-base`] : [];
}

export function changesSince(rev, { cwd = process.cwd(), head = "HEAD" } = {}) {
  const base = commitOf(cwd, rev);
  const to = commitOf(cwd, head);
  if (!base) return { base: null, files: null, problem: `找不到比较底 ${rev}` };
  if (base === to) return { base, files: [], problem: `比较底就是这个提交自己（${base.slice(0, 9)}）` };
  const out = git(cwd, ["-c", "core.quotePath=false", "diff", "--name-only", `${base}...${to}`]);
  if (out === null) return { base, files: null, problem: `没法和比较底 ${base.slice(0, 9)} 比` };
  const files = out.split("\n").filter(Boolean);
  return { base, files, problem: files.length ? null : `和比较底 ${base.slice(0, 9)} 没有差别` };
}
