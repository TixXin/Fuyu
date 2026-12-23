import { indexEntries, treeEntries } from "./syncFiles.mjs";
import { journalBusy, readJournal } from "./syncJournal.mjs";
import { INTEGRATION_BRANCH, tryGit } from "./settings.mjs";

export function filesInCommit(cwd) {
  return tryGit(["diff", "--cached", "--name-only", "--no-renames", "-z", "HEAD"], cwd).out.split("\0").filter(Boolean);
}

export function staleFiles(cwd, files) {
  const journal = readJournal(cwd);
  if (!journal?.merged || !tryGit(["merge-base", "--is-ancestor", journal.merged, "HEAD"], cwd).ok) return null;
  const [before, after, now] = [journal.head, journal.merged, "HEAD"].map((rev) => treeEntries(cwd, rev));
  const staged = indexEntries(cwd);
  const stale = files.filter((file) => before.get(file) !== after.get(file) && now.get(file) === after.get(file) && staged.get(file) !== after.get(file));
  if (!stale.length) return null;
  return [
    `✋ ${INTEGRATION_BRANCH} 上已经有这些文件的新内容，工作区里的还是旧的，现在提交会撤掉别人的改动：${stale.join("、")}`,
    journalBusy(journal)
      ? `   有一轮同步正在写文件（pid ${journal.pid}），等几秒再提交。`
      : "   上一轮同步写到一半停了。先跑 pnpm mq:sync 补完，再提交；你没提交的改动会留着。",
    "   补不完、说改了同一处时：照 git diff HEAD -- <文件> 把新来的改动手工并进去，再 git commit --no-verify 单独提交它。",
  ].join("\n");
}
