import { readFileSync, statSync } from "node:fs";
import path from "node:path";
import { claimState, groupOf, isPlaceholderTask, parseTask, sectionItems } from "./taskFile.mjs";
import { commitRef } from "./taskRules.mjs";
import { TASKS_DIR, readAll, taskPath, tryGit } from "./taskRepo.mjs";

function lines(text) {
  return (text ?? "").split("\n").map((line) => line.trim()).filter(Boolean);
}

function statusOnMain(root, id, base) {
  const old = [`${TASKS_DIR}/${id}.md`, `${TASKS_DIR}/archive/${id}.md`, `${TASKS_DIR}/archive/${groupOf(id)}/${id}.md`];
  const paths = [taskPath(id, false), taskPath(id, true), ...old];
  for (const file of paths) {
    const text = tryGit(["show", `${base}:${file}`], root);
    if (text !== null) {
      try {
        return parseTask(text).fields.status;
      } catch {
        return null;
      }
    }
  }
  return null;
}

export function doneProblems(tasks, facts) {
  const problems = [];
  const subjects = new Set([...facts.landing, ...facts.history]);
  for (const task of tasks) {
    const { id, status } = task.fields;
    if (status !== "已完成" || !facts.changed.has(id) || facts.wasDone(id)) continue;
    const refs = sectionItems(task.body, "提交").map(commitRef).filter(Boolean);
    if (refs.length === 0) {
      problems.push(`${id} 标成了已完成，但 ## 提交 里没有提交标题（\`feat(..): ..\`）或提交号`);
      continue;
    }
    for (const ref of refs) {
      if (ref.subject && !subjects.has(ref.subject)) problems.push(`${id} 的提交「${ref.subject}」既不在这次 land 里，也不在 main 上；提交标题要一字不差`);
      if (ref.hash && !facts.commitExists(ref.hash)) problems.push(`${id} 的提交号 ${ref.hash} 不存在`);
    }
  }
  return problems;
}

export function tasksAt(root, rev, files) {
  const tasks = [];
  for (const file of files) {
    const text = tryGit(["show", `${rev}:${file}`], root);
    if (text === null) continue;
    try {
      tasks.push(parseTask(text));
    } catch {
      continue;
    }
  }
  return tasks;
}

export function placeholderProblems(tasks, changed) {
  return tasks
    .filter((task) => changed.has(task.fields.id) && isPlaceholderTask(task))
    .map((task) => `${task.fields.id} 还是 pnpm tasks id 留下的占位文件，先用 pnpm tasks add ${task.fields.id} --title ... 补全，或删掉它`);
}

export function landingProblems(root, base = "origin/main") {
  const changedFiles = lines(tryGit(["diff", "--name-only", `${base}...HEAD`, "--", TASKS_DIR], root));
  if (changedFiles.length === 0) return [];
  const changed = new Set(changedFiles.map((file) => path.basename(file, ".md")));
  const headTasks = tasksAt(root, "HEAD", changedFiles);
  return [
    ...placeholderProblems(headTasks, changed),
    ...doneProblems(headTasks, {
      changed,
      landing: lines(tryGit(["log", "--format=%s", `${base}..HEAD`], root)),
      history: lines(tryGit(["log", "--format=%s", base], root)),
      commitExists: (hash) => tryGit(["cat-file", "-e", `${hash}^{commit}`], root) !== null,
      wasDone: (id) => statusOnMain(root, id, base) === "已完成",
    }),
  ];
}

export function hostReminders(root, { host, aliases = [], base = "origin/main" }) {
  const changed = lines(tryGit(["diff", "--name-only", `${base}...HEAD`], root));
  if (!changed.some((file) => !file.startsWith(`${TASKS_DIR}/`))) return [];
  return readAll(root)
    .filter((task) => claimState(task, { host, aliases }) === "mine")
    .map((task) => `本机（${host}）${task.fields.owner} 认领的 ${task.fields.id} 还是进行中：做完了用 pnpm tasks done ${task.fields.id} --commit <提交标题>，没做完用 pnpm tasks note ${task.fields.id} 留交接`);
}

export const ORPHAN_PLACEHOLDER_MS = 2 * 60 * 60 * 1000;

export function orphanPlaceholders(root, { now = Date.now(), maxAgeMs = ORPHAN_PLACEHOLDER_MS } = {}) {
  return lines(tryGit(["ls-files", "--others", "--exclude-standard", "--", TASKS_DIR], root))
    .filter((file) => file.endsWith(".md"))
    .flatMap((file) => {
      const full = path.join(root, file);
      try {
        const ageMs = now - statSync(full).mtimeMs;
        if (ageMs < maxAgeMs || !isPlaceholderTask(parseTask(readFileSync(full, "utf8")))) return [];
        return [{ id: path.basename(file, ".md"), file, hours: Math.floor(ageMs / 3600000) }];
      } catch {
        return [];
      }
    });
}

export function orphanLines(orphans) {
  return orphans.map(({ id, file, hours }) => `${id} 是 ${hours} 小时前 pnpm tasks id 留下的占位，没补全也没提交：要用就 pnpm tasks add ${id} --title ...，不用就删掉 ${file}`);
}
