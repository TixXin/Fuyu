import { mkdirSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import path from "node:path";
import { claimText, filesInScope } from "../tasks/taskFile.mjs";
import { tasksAt } from "../tasks/taskLanding.mjs";
import { TASKS_DIR, readAll } from "../tasks/taskRepo.mjs";
import { notify, selfcheck } from "./autolandAlert.mjs";
import { wakeLander, wakeNote } from "./autolandWake.mjs";
import { PEER_MAIN } from "./peerLink.mjs";
import { INTEGRATION_BRANCH, tryGit } from "./settings.mjs";
import { recoverWith } from "./sync.mjs";

export const TROUBLE_FILE = "peer-trouble.json";
export const AWAY_FILE = "peer-away.json";
export const CLASH_FILE = "peer-claims.json";
const REMIND_MS = 6 * 60 * 60_000;
const cargoUpdate = (manifest) => `pnpm heavy -- cargo update --workspace --manifest-path ${manifest}`;
const REMAKE = [
  [/(^|\/)pnpm-lock\.yaml$/, "pnpm install --lockfile-only"],
  [/^src\/fuyu\/app\/Cargo\.lock$/, cargoUpdate("src/fuyu/app/Cargo.toml")],
  [/^src\/fuyu\/Cargo\.lock$/, cargoUpdate("src/fuyu/Cargo.toml")],
  [/(^|\/)Cargo\.lock$/, cargoUpdate("src/desktop/tauri/Cargo.toml")],
  [/(^|\/)searchIndex\.json$/, "pnpm settings:index"],
  [/^packages\/plugin-services\/src\/generated\//, "pnpm gen:rust-types"],
];

export function whyStuck({ unfinished, undone = [], ...rest }) {
  if (undone.length) return `${INTEGRATION_BRANCH} 已经前移，但这些没提交的文件还没合上新来的改动，内容还是那个会话写的。先别提交它们，下一轮会接着合：${undone.map(({ file, why, original, output }) => `\n    ${file}：${why}\n      原内容 ${recoverWith(original, file)}\n      合好的 ${recoverWith(output, file)}`).join("")}`;
  return unfinished ? `上一轮写文件写到一半停了，还补不完，git status 里那些「已暂存」的先别提交：${whyLeft(rest)}` : whyLeft(rest);
}

function whyLeft({ blocked = [], busy, moved, halted, why, failed, left = [] }) {
  if (halted) return `的${halted}`;
  if (failed) return `写文件时出错：${failed}${left.length ? `；这些没能还原，或者读不出来没法核对：${left.join("、")}` : ""}`;
  if (blocked.length) return `没提交的改动挡着：${blocked.map((entry) => `${entry.file}（${entry.why}）`).join("、")}`;
  if (busy) return `git 正被别的进程占着（${busy}）`;
  if (moved) return `${INTEGRATION_BRANCH} 刚有新提交`;
  return why || "原因不明";
}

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

export function undoneTrouble(where, entries) {
  return {
    name: where === "本机" ? "peer-undone-here.json" : "peer-undone-there.json",
    key: entries.map(({ file, by }) => `${by} ${file}`).join("\n"),
    summary: `两台同步：${where}有 ${entries.length} 个文件可能撤掉了另一台的改动`,
    message: [
      "同步写文件写到一半停了，补完之前这些文件又被提交过，提交里可能是旧内容：",
      ...entries.map(({ file, incoming, by }) => `  ${file}：新来的改动在 ${incoming}，之后的提交是 ${by}`),
      "逐个核对 git show <新来的> -- <文件> 的改动现在还在不在，不在就新开一个提交补回来；两边的提交都在历史里，没有丢。",
    ].join("\n"),
    remindMs: Infinity,
    clears: "一周后",
  };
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

export function noteTrouble(dir, { key, summary, message, graceMs = 0, remindMs = REMIND_MS, name = TROUBLE_FILE, clears = "同步成功后" }, { now = Date.now(), env = process.env, wakeWith = {}, notifyUser = notify } = {}) {
  const file = path.join(dir, name);
  const before = readTrouble(file);
  const same = before?.key === key ? before : null;
  const record = { key, since: same?.since ?? now, alertedAt: same?.alertedAt ?? null, at: same?.at ?? null, summary, message };
  const due = now - record.since >= graceMs && (record.alertedAt === null || now - record.alertedAt >= remindMs);
  const time = new Date(now);
  if (due) record.at = time.toISOString();
  const save = () => writeFileSync(file, `${JSON.stringify(record, null, 2)}\n`);
  mkdirSync(dir, { recursive: true });
  save();
  if (!due) return false;
  const woke = wakeLander(dir, `[peer] ${summary}\n${message}\n这条不挡 autoland 推 PR；${clears} ${file} 会自己清掉。`, summary, { env, ...wakeWith, ref: { file: name, at: record.at }, now: time });
  record.alertedAt = now;
  save();
  selfcheck(dir, `peer：${summary}；${wakeNote(woke)}`, time);
  notifyUser("浮屿 两台同步", summary);
  return true;
}
