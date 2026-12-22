import { mkdirSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import path from "node:path";
import { claimText, filesInScope } from "../tasks/taskFile.mjs";
import { tasksAt } from "../tasks/taskLanding.mjs";
import { TASKS_DIR, readAll } from "../tasks/taskRepo.mjs";
import { notify, selfcheck } from "./autolandAlert.mjs";
import { wakeLander, wakeNote } from "./autolandWake.mjs";
import { PEER_MAIN } from "./peerLink.mjs";
import { tryGit } from "./settings.mjs";

export const TROUBLE_FILE = "peer-trouble.json";
export const AWAY_FILE = "peer-away.json";
export const CLASH_FILE = "peer-claims.json";
const REMIND_MS = 6 * 60 * 60_000;
const REMAKE = [
  [/(^|\/)pnpm-lock\.yaml$/, "pnpm install --lockfile-only"],
  [/(^|\/)Cargo\.lock$/, "pnpm heavy -- cargo update --workspace --manifest-path src/desktop/tauri/Cargo.toml"],
  [/(^|\/)searchIndex\.json$/, "pnpm settings:index"],
  [/^packages\/plugin-services\/src\/generated\//, "pnpm gen:rust-types"],
];

export function remakeCommand(file) {
  return REMAKE.find(([pattern]) => pattern.test(file))?.[1] ?? null;
}

function lastCommits(root, range, file) {
  return tryGit(["log", "--no-merges", "-3", "--format=%h %an %s", range, "--", file], root).out.split("\n").filter(Boolean);
}

function claimsOn(tasks, file) {
  return tasks.filter((task) => task.fields.status === "进行中" && filesInScope([file], task.fields.scope).length).map((task) => `${task.fields.id}（${claimText(task.fields)}）`);
}

function peerTasks(root) {
  const changed = tryGit(["diff", "--name-only", "--diff-filter=d", "HEAD", PEER_MAIN, "--", TASKS_DIR], root);
  return changed.ok ? tasksAt(root, PEER_MAIN, changed.out.split("\n").filter(Boolean)) : [];
}

export function conflictReport(root, files) {
  const base = tryGit(["merge-base", "HEAD", PEER_MAIN], root).out;
  const tasks = [...readAll(root), ...peerTasks(root)];
  const each = files.map((file) => {
    const commits = (label, side) => lastCommits(root, `${base}..${side}`, file).map((line) => `    ${label} ${line}`);
    const claims = [...new Set(claimsOn(tasks, file))];
    const remake = remakeCommand(file);
    return [
      `  ${file}`,
      ...commits("本机", "HEAD"),
      ...commits("对方", PEER_MAIN),
      claims.length ? `    认领 ${claims.join("、")}` : null,
      remake ? `    生成的文件，不手合：先取任一边的版本，再跑 ${remake}` : null,
    ].filter(Boolean).join("\n");
  });
  return [
    `两台机器的提交改了同一处，两边都没动。冲突的文件：`,
    ...each,
    "只在这台解决一次：在独立克隆里 git pull --rebase origin main，再 git fetch origin refs/remotes/peer/main、git merge FETCH_HEAD，解决、提交、跑 pnpm test:changed，然后 pnpm mq:bring，最后 pnpm mq:peer 传过去。合并以后 mq:bring 说主工作区有新提交时，用 git pull --no-rebase origin main：--rebase 会拆掉这次合并、换掉对方的提交号，冲突又回来。",
  ].join("\n");
}

function readTrouble(file) {
  try {
    return JSON.parse(readFileSync(file, "utf8"));
  } catch {
    return null;
  }
}

export function clearTrouble(dir, name = TROUBLE_FILE) {
  rmSync(path.join(dir, name), { force: true });
}

export function noteTrouble(dir, { key, summary, message, graceMs = 0, remindMs = REMIND_MS, name = TROUBLE_FILE }, { now = Date.now(), wake = wakeLander, notifyUser = notify } = {}) {
  const file = path.join(dir, name);
  const before = readTrouble(file);
  const same = before?.key === key ? before : null;
  const record = { key, since: same?.since ?? now, alertedAt: same?.alertedAt ?? null, summary, message };
  const due = now - record.since >= graceMs && (record.alertedAt === null || now - record.alertedAt >= remindMs);
  if (due) record.alertedAt = now;
  mkdirSync(dir, { recursive: true });
  writeFileSync(file, `${JSON.stringify(record, null, 2)}\n`);
  if (!due) return false;
  const woke = wake(dir, `[peer] ${summary}\n${message}\n这条不挡 autoland 推 PR；同步成功后 ${file} 会自己清掉。`, summary);
  selfcheck(dir, `peer：${summary}；${wakeNote(woke)}`, new Date(now));
  notifyUser("浮屿 两台同步", summary);
  return true;
}
