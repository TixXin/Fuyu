import { spawnSync } from "node:child_process";
import { setTimeout as delay } from "node:timers/promises";
import { thisMachine } from "../machine-name.mjs";
import { remoteGit } from "./cleanup.mjs";
import { github as realGitHub, landBranchName } from "./github.mjs";
import { INTEGRATION_BRANCH, git } from "./settings.mjs";
import { pushTry } from "./try.mjs";
import { mergedWith } from "./upto.mjs";

const POLL_MS = 30_000;
const START_LIMIT_MS = 3 * 60_000;
const TOTAL_LIMIT_MS = 90 * 60_000;
const FAILED = new Set(["failure", "cancelled", "timed_out", "startup_failure", "action_required"]);

export function ciVerdict(runs, jobs) {
  if (!runs.length) return { state: "none" };
  const failedJobs = jobs.filter((job) => FAILED.has(job.conclusion)).map((job) => job.name);
  const failedRuns = runs.filter((run) => run.status === "completed" && FAILED.has(run.conclusion));
  const finished = runs.every((run) => run.status === "completed");
  if (failedJobs.length || failedRuns.length) return { state: "failed", failed: failedJobs.length ? failedJobs : failedRuns.map((run) => run.conclusion), finished };
  if (finished) return { state: "passed", finished };
  const done = jobs.filter((job) => job.status === "completed").length;
  return { state: "running", progress: `${done}/${jobs.length} 个 job 跑完` };
}

function look(github, branch, rev) {
  const runs = github.runs(branch).filter((run) => run.headSha === rev);
  const jobs = runs.flatMap((run) => github.runJobs(run.databaseId));
  return { url: runs[0]?.url ?? "", verdict: ciVerdict(runs, jobs), runs, jobs };
}

export function onlyCancelled(runs, jobs) {
  const bad = (item) => FAILED.has(item.conclusion);
  const failedJobs = jobs.filter(bad);
  const failedRuns = runs.filter((run) => run.status === "completed" && bad(run));
  return failedJobs.length + failedRuns.length > 0 && [...failedJobs, ...failedRuns].every((item) => item.conclusion === "cancelled");
}

export function pushDraftPr({ github = realGitHub, host = null, aliases = null, head = "HEAD", branch = INTEGRATION_BRANCH, what = `本地 ${branch}`, tag = "verify", fallbackTry = pushTry } = {}) {
  const machine = host ? { host, aliases: aliases ?? [] } : thisMachine();
  const login = github.login();
  const remoteBranch = landBranchName(login, machine.host, branch);
  let existing = null;
  try {
    existing = github.findPr?.(remoteBranch) ?? null;
  } catch {
    existing = null;
  }
  if (existing && !existing.isDraft) {
    console.log(`[${tag}] ${remoteBranch} 上已有正式 PR #${existing.number}，改推 try/ 分支跑 CI 以免覆盖它。`);
    return fallbackTry({ github, host: machine.host, aliases: machine.aliases, head, branch, what, tag });
  }
  git(["fetch", "origin", INTEGRATION_BRANCH, "--quiet"]);
  const upstream = `origin/${INTEGRATION_BRANCH}`;
  const { rev, conflicts } = mergedWith(head, upstream);
  if (!rev) return { error: `${what} 和 ${upstream} 冲突${conflicts.length ? `：${conflicts.join("、")}` : ""}，先 pnpm mq:sync 或手动合并。` };
  console.log(`[${tag}] 把${what}（合上 ${upstream}，${rev.slice(0, 8)}）推到 ${remoteBranch}，经草稿 PR 跑唯一一次 CI（land 时直接复用绿勾）…`);
  const push = spawnSync("git", ["push", "--force", "origin", `${rev}:refs/heads/${remoteBranch}`], { stdio: "inherit" });
  if (push.status !== 0) return { error: "推送失败，见上面的输出。" };
  let pr = existing;
  if (!pr && github.createPr) {
    try {
      pr = github.createPr({
        head: remoteBranch,
        base: INTEGRATION_BRANCH,
        title: `chore(verify): draft ${String(head).slice(0, 9)}`,
        body: "由 `pnpm mq:verify` 自动创建的草稿 PR，CI 通过后由 `pnpm mq:land` 转为正式 PR 并复用本次检查结果直接合入。",
        draft: true,
      });
      console.log(`[${tag}] 已创建草稿 PR #${pr.number}：${pr.url}`);
    } catch (error) {
      return { error: `没能创建草稿 PR：${`${error.stderr ?? error.message}`.trim()}` };
    }
  } else if (pr) {
    console.log(`[${tag}] 已更新草稿 PR #${pr.number}：${pr.url}`);
  }
  return { rev, remoteBranch, keepBranch: true, draftPr: pr };
}

function finish(remote, branch, ok, detail, url, finished, keepBranch = false) {
  const where = url ? `（${url}）` : "";
  if (keepBranch) {
    return { ok, detail: `${detail}${where}${ok ? "；草稿 PR 保留待 mq:land 复用绿勾" : ""}` };
  }
  if (!finished) return { ok, detail: `${detail}${where}；CI 还在跑，${branch} 先留着，跑完后 pnpm mq:try --clean 删` };
  const error = remote.remove(branch);
  return { ok, detail: `${detail}${where}${error ? `；没能删掉 ${branch}：${error}，稍后 pnpm mq:try --clean` : ""}` };
}

export async function runCi({ sha, github = realGitHub, remote = remoteGit, host = null, aliases = null, push = pushDraftPr, sleep = delay, now = Date.now, state = {} }) {
  let pushed;
  try {
    pushed = push({ github, host, aliases, head: sha, what: `提交 ${sha.slice(0, 9)}`, tag: "verify" });
  } catch (error) {
    return { ok: false, detail: `没能推送 CI 分支：${`${error.stderr ?? error.message}`.trim()}；没网时加 --no-ci，之后 --only ci 补上` };
  }
  if (pushed.error) return { ok: false, detail: pushed.error };
  const { rev, remoteBranch, keepBranch = false } = pushed;
  const start = now();
  let url = "";
  let reran = false;
  for (;;) {
    let seen = null;
    try {
      seen = look(github, remoteBranch, rev);
      url = seen.url || url;
    } catch (error) {
      state.lastLine = `查 CI 失败，稍后再查：${`${error.stderr ?? error.message}`.trim().split("\n")[0]}`;
    }
    const verdict = seen?.verdict;
    if (verdict?.state === "passed") return finish(remote, remoteBranch, true, "", url, true, keepBranch);
    if (verdict?.state === "failed" && !reran && onlyCancelled(seen.runs, seen.jobs)) {
      if (verdict.finished) {
        const ids = seen.runs.filter((run) => run.conclusion === "cancelled" || run.status === "completed").map((run) => run.databaseId);
        try {
          for (const id of new Set(ids)) github.rerunFailed(id);
          reran = true;
          console.log(`[verify] CI 被取消了（${verdict.failed.join("、")}），已 gh run rerun --failed 重跑一次，接着等${url ? `：${url}` : ""}`);
        } catch (error) {
          return finish(remote, remoteBranch, false, `CI 被取消，重跑也没发起来：${`${error.stderr ?? error.message}`.trim().split("\n")[0]}`, url, true, keepBranch);
        }
      } else state.lastLine = `有 job 被取消，等这次跑完后重跑${url ? ` · ${url}` : ""}`;
      await sleep(POLL_MS);
      continue;
    }
    if (verdict?.state === "failed") return finish(remote, remoteBranch, false, `挂了：${verdict.failed.join("、")}`, url, verdict.finished, keepBranch);
    const waited = now() - start;
    if (verdict?.state === "none" && waited > START_LIMIT_MS) return { ok: false, detail: `CI 没在 ${remoteBranch} 上跑起来，稍后 gh run list --branch ${remoteBranch} 看` };
    if (waited > TOTAL_LIMIT_MS) return finish(remote, remoteBranch, false, "等了 90 分钟还没跑完", url, false, keepBranch);
    if (verdict?.state === "running") state.lastLine = `${verdict.progress}${url ? ` · ${url}` : ""}`;
    await sleep(POLL_MS);
  }
}
