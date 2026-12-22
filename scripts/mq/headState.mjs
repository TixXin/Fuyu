import { existsSync } from "node:fs";
import path from "node:path";
import { SEQUENCES } from "./checkCommit.mjs";
import { INTEGRATION_BRANCH, tryGit } from "./settings.mjs";

const NAMES = { MERGE_HEAD: "merge", CHERRY_PICK_HEAD: "cherry-pick", REVERT_HEAD: "revert", "rebase-merge": "rebase", "rebase-apply": "rebase 或 am" };

export function whyHalted(cwd) {
  const gitDir = tryGit(["rev-parse", "--absolute-git-dir"], cwd).out;
  const found = SEQUENCES.find((name) => existsSync(path.join(gitDir, name)));
  if (found) return `主工作区有一次 ${NAMES[found]} 做到一半，不能同步。先找是哪个会话开始的，由它做完或撤销；别人不要直接 git ${NAMES[found].split(" ")[0]} --abort，它可能冲掉别的会话没提交的改动`;
  const branch = tryGit(["symbolic-ref", "--short", "--quiet", "HEAD"], cwd);
  if (!branch.ok) return `主工作区的 HEAD 是游离的（${tryGit(["rev-parse", "--short=9", "HEAD"], cwd).out}），不在 ${INTEGRATION_BRANCH} 上，不能同步。先查清是谁切走的，再切回 ${INTEGRATION_BRANCH}`;
  return branch.out === INTEGRATION_BRANCH ? null : `主工作区在分支 ${branch.out} 上，不在 ${INTEGRATION_BRANCH} 上，不能同步`;
}
