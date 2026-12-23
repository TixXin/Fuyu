import { spawnSync } from "node:child_process";
import { existsSync, readFileSync, unlinkSync } from "node:fs";
import path from "node:path";
import { fileURLToPath } from "node:url";
import { boardLines, blockers, index, jsonRows, nextLines, relationLines } from "./taskBoard.mjs";
import {
  CLOSED_STATUSES, OPEN_STATUSES, addLine, claimState, claimText, claimed, filesInScope, formatAddBody, formatTask, isPlaceholderTask,
  isTaskId, parseTask, scopeOverlap, splitList, unclaimed,
} from "./taskFile.mjs";
import { thisMachine } from "../mq/machine-name.mjs";
import { swapClaims, warnClashes } from "../mq/peerClaims.mjs";
import { dirtyLines, dirtyReport, readDirty } from "./taskDirty.mjs";
import { closeReminder } from "./taskIssues.mjs";
import { createFileExclusive, parseAddTarget, reserveNextId, usedIds, verifyIssueTitleId } from "./taskIds.mjs";
import { syncLabelsForTaskAction } from "./taskLabels.mjs";
import { peerTasks } from "./taskPeers.mjs";
import { hostReminders, landingProblems, orphanLines, orphanPlaceholders } from "./taskLanding.mjs";
import {
  checkTasks, findTask, git, load, nowText, readAll, readGroups, save, staleOf, taskOnMain, taskPath, todayText, tryGit,
} from "./taskRepo.mjs";

export { checkTasks } from "./taskRepo.mjs";
export { staleReason } from "./taskRepo.mjs";

const FLAGS = ["--all", "--json", "--takeover", "--no-commit", "--claim", "--force", "--no-labels"];
const VALUE_COMMIT_COMMANDS = new Set(["done"]);

export function parseArgs(argv, command = "") {
  const valueCommit = VALUE_COMMIT_COMMANDS.has(command);
  const options = { _: [], commit: valueCommit ? [] : false };
  for (let i = 0; i < argv.length; i += 1) {
    const arg = argv[i];
    if (!arg.startsWith("--")) options._.push(arg);
    else if (FLAGS.includes(arg)) options[arg.slice(2)] = true;
    else if (arg === "--commit") {
      if (valueCommit) options.commit.push(argv[(i += 1)] ?? "");
      else options.commit = true;
    } else options[arg.slice(2)] = argv[(i += 1)] ?? "";
  }
  return options;
}

function run(command, args) {
  return spawnSync(command, args, { stdio: "inherit", shell: process.platform === "win32" }).status ?? 1;
}

function fetchMain() {
  if (run("git", ["fetch", "-q", "origin", "main"]) !== 0) console.warn("取不到 origin/main，只按本地的任务文件判断");
}

function commitTasks(root, paths, message, { commit = false, noCommit = false } = {}) {
  if (!commit || noCommit) return 0;
  git(["-C", root, "add", "-A", "--", ...paths]);
  git(["-C", root, "commit", "-q", "-m", message, "--", ...paths]);
  console.log(`已提交「${message}」（只含任务文件），随下一批 PR 推上去：pnpm mq:land --yes`);
  return 0;
}

function sessionName(options) {
  return options.as || process.env.FUYU_SESSION_NAME || process.env.FOCUSD_SESSION_NAME || "";
}

function me(options) {
  return { owner: sessionName(options), ...thisMachine() };
}

function claimOf(root, task) {
  const elsewhere = [taskOnMain(root, task.fields.id), ...peerTasks(root).filter((theirs) => theirs.fields.id === task.fields.id)];
  return claimState(task, {}) === "free" ? elsewhere.find((theirs) => theirs && claimState(theirs, {}) !== "free") ?? task : task;
}

async function claim(root, options, added = []) {
  const ids = options._;
  if (ids.length === 0 || !ids.every(isTaskId)) throw new Error("用法：pnpm task:claim <编号...> [--as 会话名] [--scope a/,b.ts] [--commit]");
  if (!added.length) fetchMain();
  const linked = swapClaims(root);
  const owner = sessionName(options);
  if (!owner) throw new Error("认领要写会话名：--as <会话名>（ListAgents 里自己的名字）");
  const self = me(options);
  const scope = options.scope ? splitList(options.scope) : undefined;
  const all = readAll(root);
  const { byId, children } = index(all);
  const peers = peerTasks(root);
  const taking = [];
  for (const id of ids) {
    const task = load(root, id);
    if (!added.length && isPlaceholderTask(task)) throw new Error(`${id} 还是占位文件，先用 pnpm tasks add ${id} --title ... 补全`);
    if (CLOSED_STATUSES.includes(task.fields.status)) throw new Error(`${id} 的状态是「${task.fields.status}」，不能认领`);
    if ((children.get(id) ?? []).length) throw new Error(`${id} 有子任务，认领其中一项：pnpm tasks show ${id}`);
    const current = claimOf(root, task);
    const state = claimState(current, self);
    if (state === "mine") {
      console.log(`${id} 已经是你的（${claimText(current.fields)}），不用再认领`);
      continue;
    }
    if (state === "theirs") {
      const stale = staleOf(root, current);
      if (!stale) throw new Error(`${id} 正由 ${claimText(current.fields)} 进行中；换一项`);
      if (!options.takeover) throw new Error(`${id} 的认领已失效（${stale}）。先给 ${current.fields.owner} 发消息说明，再加 --takeover 接手`);
      console.log(`接手 ${id}：原认领 ${current.fields.owner} 已失效（${stale}）`);
    }
    const waiting = blockers(task, byId);
    if (waiting.length && !options.force) throw new Error(`${id} 还在等 ${waiting.join("、")} 完成；确实要先做，加 --force`);
    if (task.fields.needs === "user" && !options.force) throw new Error(`${id} 只有用户本人能做（needs: user）；用户让你做时加 --force`);
    for (const theirs of [...peers, ...all.filter((one) => !peers.some((theirs) => theirs.fields.id === one.fields.id))]) {
      if (theirs.fields.id === id || claimState(theirs, self) !== "theirs") continue;
      const overlap = scopeOverlap(scope ?? task.fields.scope, theirs.fields.scope);
      if (overlap.length) console.warn(`注意：${theirs.fields.id}（${theirs.fields.owner}）也在改 ${overlap.join("、")}`);
    }
    save(root, claimed(task, { owner, host: self.host, at: nowText(), scope }));
    taking.push(id);
    if (task.fields.issue) console.log(`${id} 对应 issue #${task.fields.issue}：动手前先在 issue 下回复认领、核实结果和打算怎么改（docs/tasks/README.md「GitHub issue」）`);
  }
  if (linked && taking.length) swapClaims(root);
  warnClashes(root, ids);
  if (taking.length === 0) return 0;
  const files = taking.map((id) => taskPath(id, false));
  const verb = added.length ? "adds and takes" : "takes";
  if (options.commit === true && !options["no-commit"]) {
    return commitTasks(root, files, `docs(tasks): ${owner} ${verb} ${taking.join(", ")}`, { commit: true });
  }
  console.log(`已${added.length ? "建并" : ""}认领 ${taking.join("、")}（只改了任务文件，未单独提交）；随第一个功能提交一起带上（加 --commit 可单独提交）`);
  return 0;
}

function checkPrefix(root, prefix) {
  const codes = readGroups(root).map((group) => group.code);
  if (!codes.includes(prefix[0])) throw new Error(`编号的首字母是分组，只能是 ${codes.join(" / ")}（见 docs/tasks/README.md）`);
}

async function pickId(root, options) {
  const [prefix = ""] = options._;
  if (!isTaskId(prefix) && !/^[A-Z]$/.test(prefix)) throw new Error("用法：pnpm tasks id <分组字母 | 父编号>，例如 pnpm tasks id B、pnpm tasks id B6.2");
  checkPrefix(root, prefix);
  const linked = swapClaims(root);
  const used = await usedIds(root);
  if (prefix.length > 1 && !used.has(prefix)) throw new Error(`没有任务 ${prefix}，不能给它挑子任务编号`);
  const { id, file } = reserveNextId(root, prefix, used);
  if (linked) swapClaims(root);
  console.log(id);
  console.warn(`已建占位 ${file}：接着用 pnpm tasks add ${id} --title ... 补全；不用这个号就删掉它，不然会一直挂在没提交的文件里`);
  return 0;
}

function isLocalPlaceholder(file) {
  try {
    return isPlaceholderTask(parseTask(readFileSync(file, "utf8")));
  } catch {
    return false;
  }
}

async function add(root, options) {
  const target = parseAddTarget(options._[0]);
  if (!target || !options.title) throw new Error("用法：pnpm tasks add <编号 | 分组字母 | 父编号.next> --title .. [--parent ..] [--depends a,b] [--needs user] [--issue 13] [--body ..] [--claim] [--commit] [--no-labels]");
  let id = target.mode === "exact" ? target.id : target.prefix;
  checkPrefix(root, id);
  if (target.mode === "child") {
    if (!findTask(root, target.prefix)) throw new Error(`没有父任务 ${target.prefix}`);
    if (options.parent && options.parent !== target.prefix) throw new Error(`${options._[0]} 的父任务是 ${target.prefix}，和 --parent ${options.parent} 不一致`);
  } else if (options.parent && !findTask(root, options.parent)) {
    throw new Error(`没有父任务 ${options.parent}`);
  }
  const parent = target.mode === "child" ? target.prefix : options.parent;
  const depends = splitList(options.depends);
  for (const other of depends) if (!findTask(root, other)) throw new Error(`没有任务 ${other}`);
  const status = options.status ?? "待做";
  if (!OPEN_STATUSES.includes(status)) throw new Error(`新任务的状态只能是 ${OPEN_STATUSES.join(" / ")}`);
  const existing = target.mode === "exact" ? findTask(root, id) : null;
  const reusingPlaceholder = Boolean(existing && isLocalPlaceholder(existing));
  if (existing && !reusingPlaceholder) {
    const dot = id.lastIndexOf(".");
    const hint = dot > 0 ? `；自动取下一个子编号：pnpm tasks add ${id.slice(0, dot)}.next --title ...` : "";
    throw new Error(`${id} 已经存在${hint}`);
  }
  if (target.mode === "exact" && options.issue) await verifyIssueTitleId(id, options.issue);
  swapClaims(root);
  const used = await usedIds(root, {
    skipIssue: Number(options.issue) || undefined,
    skipLocalId: reusingPlaceholder ? id : undefined,
  });
  const baseFields = { title: options.title, status, scope: [], depends, parent, needs: options.needs, issue: options.issue };
  const body = formatAddBody(options.body);
  if (target.mode !== "exact") {
    const reserved = reserveNextId(root, target.prefix, used, {
      parent,
      content: (picked) => formatTask({ fields: { id: picked, ...baseFields }, body }),
    });
    id = reserved.id;
    if (options.issue) {
      try {
        await verifyIssueTitleId(id, options.issue);
      } catch (error) {
        try {
          unlinkSync(path.join(root, reserved.file));
        } catch (cleanupError) {
          if (cleanupError?.code !== "ENOENT") throw cleanupError;
        }
        throw error;
      }
    }
  } else {
    if (used.has(id)) {
      if (reusingPlaceholder && existing && tryGit(["-C", root, "ls-files", "--error-unmatch", taskPath(id, false)]) === null) {
        try {
          unlinkSync(existing);
        } catch (error) {
          if (error?.code !== "ENOENT") throw error;
        }
      }
      throw new Error(`${id} 已经在 ${used.get(id)} 用掉了；换一个：pnpm tasks id ${id[0]}`);
    }
    const task = { fields: { id, ...baseFields }, body };
    if (reusingPlaceholder) {
      save(root, task);
    } else {
      try {
        createFileExclusive(path.join(root, taskPath(id, false)), formatTask(task));
      } catch (error) {
        if (error?.code === "EEXIST") throw new Error(`${id} 已经存在`);
        throw error;
      }
    }
  }
  options._[0] = id;
  if (options.claim) return claim(root, { ...options, _: [id] }, [id]);
  console.log(`已建 ${taskPath(id, false)}；和其他改动一起提交（马上要做就用 --claim，建好并认领；加 --commit 可单独提交）`);
  return 0;
}

function close(root, options, status) {
  const [id] = options._;
  const task = load(root, id);
  if (CLOSED_STATUSES.includes(task.fields.status)) throw new Error(`${id} 已经是「${task.fields.status}」`);
  const open = readAll(root).filter((child) => child.fields.parent === id && OPEN_STATUSES.includes(child.fields.status));
  if (open.length) throw new Error(`${id} 还有没结束的子任务：${open.map((child) => child.fields.id).join("、")}`);
  const { host: _host, lane: _lane, claimed: _claimed, ...fields } = task.fields;
  fields.scope = [];
  let body = task.body;
  if (status === "已完成") {
    const subjects = options.commit;
    if (subjects.length === 0) throw new Error("加 --commit \"<功能提交的标题>\"（或已有的提交号），然后和功能改动放在同一个提交里");
    for (const subject of subjects) body = addLine(body, "提交", /^[0-9a-f]{7,40}$/.test(subject) ? subject : `\`${subject}\``);
    fields.done = todayText();
  } else {
    if (!options.reason) throw new Error("用法：pnpm tasks drop <编号> --reason \"为什么不做\"");
    body = addLine(body, "备注", `${todayText()} 不做：${options.reason}`);
  }
  const { byId } = index(readAll(root));
  const waiting = blockers(task, byId);
  if (status === "已完成" && waiting.length) console.warn(`注意：${id} 依赖的 ${waiting.join("、")} 还没结束`);
  const file = save(root, { fields: { ...fields, status }, body });
  const when = status === "已完成" ? "和功能改动放在同一个提交里" : "提交它（可以单独提交，也可以随别的改动）";
  console.log(`${id} 已标为「${status}」并移到 ${file}；${when}`);
  const reminder = status === "已完成" ? closeReminder(fields) : null;
  if (reminder) console.log(reminder);
  return 0;
}

function release(root, options) {
  const [id] = options._;
  const task = load(root, id);
  if (claimState(task, me(options)) !== "mine") throw new Error(`${id} 不是你认领的（${claimText(task.fields)}）；用 --as <会话名> 说明你是谁`);
  let next = unclaimed(task, "待做");
  if (options.reason) next = { ...next, body: addLine(next.body, "交接", `${nowText()} ${task.fields.owner}：放回，${options.reason}`) };
  save(root, next);
  return commitTasks(root, [taskPath(id, false)], `docs(tasks): ${task.fields.owner} gives back ${id}`, {
    commit: true,
    noCommit: Boolean(options["no-commit"]),
  });
}

function conflicts(root) {
  run("git", ["fetch", "-q", "origin"]);
  const result = spawnSync("git", ["merge-tree", "--write-tree", "--name-only", "--no-messages", "origin/main", "HEAD"], { encoding: "utf8" });
  const files = result.stdout.trim().split("\n").slice(1).filter(Boolean);
  if (result.status === 1) console.log(`和 origin/main 冲突的文件：\n  ${files.join("\n  ")}`);
  else if (result.status === 0) console.log("和 origin/main 没有冲突。");
  else console.error(result.stderr.trim());
  const changed = (tryGit(["diff", "--name-only", "origin/main...HEAD"]) ?? "").split("\n").filter(Boolean);
  const self = me({});
  let shared = 0;
  for (const task of readAll(root)) {
    if (claimState(task, self) !== "theirs") continue;
    const touched = filesInScope(changed, task.fields.scope);
    if (touched.length) {
      shared += 1;
      console.log(`${task.fields.id}（${claimText(task.fields)}）声明了这些文件：${touched.join("、")}`);
    }
  }
  return result.status === 1 || shared > 0 ? 1 : 0;
}

function show(root, id) {
  const file = findTask(root, id);
  if (!file) throw new Error(`没有任务 ${id}`);
  const task = load(root, id);
  console.log(`# ${path.relative(root, file).replaceAll("\\", "/")}\n`);
  console.log(formatTask(task));
  const lines = relationLines(task, readAll(root), { exists: (link) => existsSync(path.join(root, link)) });
  if (lines.length) console.log(lines.join("\n"));
  return 0;
}

function landing(root, base = "origin/main") {
  for (const line of hostReminders(root, { ...thisMachine(), base })) console.warn(`[tasks] ${line}`);
  for (const line of orphanLines(orphanPlaceholders(root))) console.warn(`[tasks] ${line}`);
  const problems = landingProblems(root, base);
  for (const problem of problems) console.error(`[tasks] ${problem}`);
  return problems.length ? 1 : 0;
}

function withLabels(root, action, options, code) {
  if (code === 0) syncLabelsForTaskAction(root, action, options);
  return code;
}

async function main(argv) {
  const root = git(["rev-parse", "--show-toplevel"]);
  const [command = "list", ...rest] = argv;
  const action = command.startsWith("--") ? "list" : command;
  const options = parseArgs(command.startsWith("--") ? argv : rest, action);
  const groups = () => readGroups(root);
  const stale = (task) => staleOf(root, task);
  switch (action) {
    case "list":
      if (options.json) console.log(JSON.stringify(jsonRows(readAll(root), { stale, all: options.all }), null, 2));
      else {
        console.log(boardLines(readAll(root), { groups: groups(), stale, all: options.all }).join("\n"));
        for (const line of orphanLines(orphanPlaceholders(root))) console.warn(`\n[tasks] ${line}`);
      }
      return 0;
    case "next":
      console.log(nextLines(readAll(root), { groups: groups(), stale }).join("\n"));
      for (const line of orphanLines(orphanPlaceholders(root))) console.warn(`\n[tasks] ${line}`);
      return 0;
    case "show":
      return show(root, options._[0]);
    case "claim":
      return withLabels(root, action, options, await claim(root, options));
    case "add":
      return withLabels(root, action, options, await add(root, options));
    case "id":
      return pickId(root, options);
    case "done":
      return withLabels(root, action, options, close(root, options, "已完成"));
    case "drop":
      return withLabels(root, action, options, close(root, options, "不做"));
    case "note": {
      const [id, ...words] = options._;
      const task = load(root, id);
      if (words.length === 0) throw new Error("用法：pnpm tasks note <编号> <进度和下一步>");
      const who = sessionName(options) || task.fields.owner || "";
      const file = save(root, { ...task, body: addLine(task.body, "交接", `${nowText()}${who ? ` ${who}` : ""}：${words.join(" ")}`) });
      if (options.commit === true && !options["no-commit"]) {
        return commitTasks(root, [file], `docs(tasks): ${who || "session"} notes ${id}`, { commit: true });
      }
      console.log(`已记入 ${file} 的交接（未单独提交）；随下一次提交带上（加 --commit 可单独提交）`);
      return 0;
    }
    case "release":
      return withLabels(root, action, options, release(root, options));
    case "stale": {
      const list = readAll(root).filter((task) => stale(task));
      for (const task of list) console.log(`${task.fields.id}  ${task.fields.owner}：${stale(task)}`);
      if (list.length === 0) console.log("没有失效的认领。");
      return 0;
    }
    case "conflicts":
      return conflicts(root);
    case "dirty": {
      const report = dirtyReport(readDirty(root), readAll(root), { quietHours: Number(options["quiet-hours"]) || undefined });
      if (options.json) console.log(JSON.stringify(report, null, 2));
      else console.log(dirtyLines(report).join("\n"));
      return 0;
    }
    case "check": {
      const problems = checkTasks(root);
      for (const problem of problems) console.error(problem);
      if (problems.length === 0) console.log(`[tasks] ${readAll(root).length} task files are fine`);
      return problems.length ? 1 : 0;
    }
    case "landing":
      return landing(root, options._[0]);
    default:
      throw new Error(`未知命令 ${command}；见 scripts/tasks/tasks.mjs 开头的说明`);
  }
}

if (process.argv[1] && path.resolve(process.argv[1]) === fileURLToPath(import.meta.url)) {
  main(process.argv.slice(2))
    .then((code) => { process.exitCode = code; })
    .catch((error) => {
      console.error(error.message);
      process.exitCode = 1;
    });
}
